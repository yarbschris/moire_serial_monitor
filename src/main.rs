use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use chrono::Local;
use clap::Parser;
use regex::Regex;

#[derive(Parser)]
#[command(about = "Monitor serial port for MoireSensor readings and log them to a file")]
struct Args {
    /// Serial port (e.g. /dev/tty.usbserial-0001 or COM3)
    #[arg(short, long)]
    port: String,

    /// Baud rate
    #[arg(short, long, default_value_t = 115200)]
    baud: u32,

    /// Output log file
    #[arg(short, long, default_value = "sensor_log.txt")]
    output: String,
}

#[derive(Debug)]
struct SensorReading {
    device_id: String,
    temp: f32,
    hum: f32,
    lux: f32,
    pulse: u32,
    bat: u8,
}

fn strip_ansi(s: &str) -> String {
    let re = Regex::new(r"\x1b\[[0-9;]*[a-zA-Z]").expect("valid regex");
    re.replace_all(s, "").into_owned()
}

fn parse_reading(line: &str) -> Option<SensorReading> {
    let id_re = Regex::new(r"MoireSensor: received from (0x[0-9a-fA-F]+)").ok()?;
    let device_id = id_re.captures(line)?.get(1)?.as_str().to_string();

    let temp = parse_field::<f32>(line, r"temp=([0-9.]+)")?;
    let hum = parse_field::<f32>(line, r"hum=([0-9.]+)")?;
    let lux = parse_field::<f32>(line, r"lux=([0-9.]+)")?;
    let pulse = parse_field::<u32>(line, r"pulse=([0-9]+)")?;
    let bat = parse_field::<u8>(line, r"bat=([0-9]+)")?;

    Some(SensorReading { device_id, temp, hum, lux, pulse, bat })
}

fn parse_field<T: std::str::FromStr>(line: &str, pattern: &str) -> Option<T> {
    let re = Regex::new(pattern).ok()?;
    re.captures(line)?.get(1)?.as_str().parse().ok()
}

fn main() {
    let args = Args::parse();

    let port = serialport::new(&args.port, args.baud)
        .timeout(Duration::from_millis(1000))
        .open()
        .unwrap_or_else(|e| {
            eprintln!("Failed to open serial port '{}': {}", args.port, e);
            std::process::exit(1);
        });

    let mut log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&args.output)
        .unwrap_or_else(|e| {
            eprintln!("Failed to open log file '{}': {}", args.output, e);
            std::process::exit(1);
        });

    println!("Listening on {} at {} baud. Logging to '{}'.", args.port, args.baud, args.output);

    let reader = BufReader::new(port);
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
            Err(e) => {
                eprintln!("Read error: {}", e);
                break;
            }
        };

        let clean = strip_ansi(&line);
        if !clean.contains("MoireSensor: received from") {
            continue;
        }

        match parse_reading(&clean) {
            Some(r) => {
                let now = Local::now().format("%Y-%m-%d %H:%M:%S");
                let entry = format!(
                    "{} | device={} temp={:.2}C hum={:.2}% lux={:.2} pulse={} bat={}%\n",
                    now, r.device_id, r.temp, r.hum, r.lux, r.pulse, r.bat
                );
                print!("{}", entry);
                if let Err(e) = log_file.write_all(entry.as_bytes()) {
                    eprintln!("Failed to write to log: {}", e);
                }
            }
            None => {
                eprintln!("Failed to parse sensor line: {}", line);
            }
        }
    }
}
