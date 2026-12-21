//! Command-line options.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// What was asked for on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The address to listen on. Only this machine, unless told otherwise.
    pub listen: IpAddr,
    pub port: u16,
    /// The seed new games start from, instead of one from the clock.
    pub seed: Option<u64>,
    /// Which map in `data/maps/` new games start on.
    pub ship: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            listen: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 8080,
            seed: None,
            ship: None,
        }
    }
}

/// The result of reading the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Run(Options),
    Help,
}

pub const USAGE: &str = "\
usage: nighthawk-server [--port <number>] [--listen <address>]
                        [--ship <name>] [--seed <number>]

  --port <number>     the port to answer on (default 8080)
  --listen <address>  the IP address to answer on. The default, 127.0.0.1,
                      is only this machine. To play from your other Tailscale
                      devices, give this machine's Tailscale address:
                        --listen \"$(tailscale ip -4)\"
                      0.0.0.0 answers on every network this machine is on.
                      There is no password: whoever can reach it can play.
  --ship <name>       start new games on another ship in data/maps/
  --seed <number>     start new games from this seed
  -h, --help          show this help";

/// Reads the arguments that follow the program name.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut options = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        // `--port=9000` works as well as `--port 9000`.
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag.to_string(), Some(value.to_string())),
            None => (arg, None),
        };
        if flag == "-h" || flag == "--help" {
            return Ok(Parsed::Help);
        }
        if !["--port", "--listen", "--ship", "--seed"].contains(&flag.as_str()) {
            return Err(format!("unknown option {flag:?}"));
        }
        let value = inline
            .or_else(|| args.next())
            .ok_or_else(|| format!("{flag} needs a value"))?;
        set(&mut options, &flag, value)?;
    }
    Ok(Parsed::Run(options))
}

/// Sets the option `flag` to `value`.
fn set(options: &mut Options, flag: &str, value: String) -> Result<(), String> {
    match flag {
        "--port" => {
            options.port = value
                .parse()
                .map_err(|_| format!("{value:?} isn't a port (0 to 65535)"))?;
        }
        "--listen" => {
            options.listen = value
                .parse()
                .map_err(|_| format!("{value:?} isn't an IP address, like 127.0.0.1"))?;
        }
        "--seed" => {
            let seed = value.parse();
            options.seed = Some(seed.map_err(|_| format!("{value:?} isn't a seed"))?);
        }
        _ => options.ship = Some(value),
    }
    Ok(())
}

/// What to print once it's running: where to point a browser.
/// `at` is where it really listens: `--port 0` lets the system choose.
pub fn welcome(at: SocketAddr) -> String {
    let port = at.port();
    let address = match at.ip() {
        ip if ip.is_unspecified() || ip.is_loopback() => format!("http://localhost:{port}"),
        IpAddr::V6(ip) => format!("http://[{ip}]:{port}"),
        IpAddr::V4(ip) => format!("http://{ip}:{port}"),
    };
    let further = match at.ip().is_loopback() {
        true => "Only this machine can reach it; --help says how to play from your phone.".into(),
        false => format!(
            "From another device, use this machine's name: http://<name>:{port}\n\
             Anyone who can reach that address can play your game."
        ),
    };
    format!("Nighthawk is at {address}\n{further}\nCtrl-C saves and stops.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Parsed, String> {
        parse_args(line.split_whitespace().map(String::from))
    }

    #[test]
    fn with_no_options_only_this_machine_is_answered() {
        let Parsed::Run(options) = parse("").unwrap() else {
            panic!("help")
        };
        assert!(options.listen.is_loopback());
        assert_eq!(options.port, 8080);
    }

    #[test]
    fn every_option_can_be_set_either_way_round() {
        let expected = Options {
            listen: "100.64.0.1".parse().unwrap(),
            port: 9000,
            seed: Some(42),
            ship: Some("aft_ring".into()),
        };
        for line in [
            "--listen 100.64.0.1 --port 9000 --seed 42 --ship aft_ring",
            "--listen=100.64.0.1 --port=9000 --seed=42 --ship=aft_ring",
        ] {
            assert_eq!(parse(line), Ok(Parsed::Run(expected.clone())));
        }
        assert_eq!(parse("--port 1 -h"), Ok(Parsed::Help));
    }

    #[test]
    fn mistakes_say_what_is_wrong() {
        for (line, says) in [
            ("--port", "--port needs a value"),
            ("--port 99999", "isn't a port"),
            ("--listen hydrogen", "isn't an IP address"),
            ("--seed x", "isn't a seed"),
            ("--colour", "unknown option"),
        ] {
            assert!(parse(line).unwrap_err().contains(says), "{line}");
        }
    }

    #[test]
    fn the_welcome_says_where_to_go_and_who_else_can() {
        let at = |listen: &str| welcome(SocketAddr::new(listen.parse().unwrap(), 8080));
        assert!(at("127.0.0.1").contains("http://localhost:8080\nOnly this machine"));
        assert!(at("100.64.0.1").contains("http://100.64.0.1:8080"));
        assert!(at("fd7a::1").contains("http://[fd7a::1]:8080"));
        assert!(at("0.0.0.0").contains("Anyone who can reach"));
    }
}
