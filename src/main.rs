use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

mod config;
mod mqtt_utils;
mod protocol;
mod utils;
mod vehicle_simulator;
mod mqtt_handler;

use vehicle_simulator::VehicleSimulator;
use mqtt_handler::{create_and_connect, subscribe_vda_messages, publish_vda_messages};

#[tokio::main]
async fn main() {
    let config_path = parse_config_path();
    let config = crate::config::get_config(&config_path);

    for robot_index in 0..config.settings.robot_count {
        spawn_vehicle_simulator(config.clone(), robot_index).await;
    }

    // Keep the main thread alive
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn parse_config_path() -> String {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" | "-c" => match args.next() {
                Some(path) => return path,
                None => {
                    eprintln!("Error: {} requires a path argument", arg);
                    std::process::exit(2);
                }
            },
            s if s.starts_with("--config=") => {
                return s.trim_start_matches("--config=").to_string();
            }
            "--help" | "-h" => {
                println!("Usage: vda5050_vehicle_simulator [--config <path>]");
                println!("  --config, -c <path>   Path to the TOML config (default: ./config.toml)");
                std::process::exit(0);
            }
            _ => {}
        }
    }
    "config.toml".to_string()
}

async fn spawn_vehicle_simulator(config: config::Config, robot_index: u32) {
    // Create vehicle-specific configuration
    let mut vehicle_config = config.clone();
    if vehicle_config.settings.robot_count > 1 {
        vehicle_config.vehicle.serial_number = format!("{}{}", config.vehicle.serial_number, robot_index + 1);
    }
    
    // Create and share vehicle simulator
    let vehicle_simulator = VehicleSimulator::new(vehicle_config.clone());
    let shared_simulator = Arc::new(Mutex::new(vehicle_simulator));

    // One MQTT connection shared by both tasks. AWS IoT Core (and most brokers)
    // disconnect duplicate client_ids, so we must not open a second connection.
    let (mqtt_client, message_stream) = create_and_connect(&vehicle_config).await;

    // Spawn MQTT subscription task
    tokio::spawn(subscribe_vda_messages(
        vehicle_config,
        mqtt_client.clone(),
        message_stream,
        Arc::clone(&shared_simulator),
    ));

    // Spawn MQTT publishing task
    tokio::spawn(publish_vda_messages(
        mqtt_client,
        Arc::clone(&shared_simulator),
        config.settings.state_frequency,
        config.settings.visualization_frequency,
    ));
}
