//! The proxy chosen in the system's network settings, which only browsers use by themselves.

use ureq::Proxy;

/// Environment variables come first. Read before every request, so a change needs no restart.
pub fn current() -> Option<Proxy> {
    Proxy::try_from_env().or_else(|| Proxy::new(&system()?).ok())
}

/// "host:port", "http://host:port", or one address per protocol: "http=host:port;https=host:port".
#[cfg(any(windows, test))]
fn parse(setting: &str) -> Option<String> {
    let entries = || setting.split([';', ' ']).map(str::trim);
    let named = |protocol: &str| {
        entries().find_map(|e| {
            let (name, address) = e.split_once('=')?;
            name.eq_ignore_ascii_case(protocol).then_some(address)
        })
    };
    let address = named("https")
        .or_else(|| named("http"))
        .or_else(|| entries().find(|e| !e.is_empty() && !e.contains('=')))?;
    Some(if address.contains("://") {
        address.to_owned()
    } else {
        format!("http://{address}")
    })
}

#[cfg(windows)]
fn system() -> Option<String> {
    let key = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    if key.get_u32("ProxyEnable").ok()? == 0 {
        return None;
    }
    parse(&key.get_string("ProxyServer").ok()?)
}

#[cfg(target_os = "macos")]
fn system() -> Option<String> {
    use system_configuration::{
        core_foundation::{base::CFType, number::CFNumber, string::CFString},
        dynamic_store::SCDynamicStoreBuilder,
    };

    let settings = SCDynamicStoreBuilder::new("Echoic")
        .build()?
        .get_proxies()?;
    let value = |name: &'static str| -> Option<CFType> {
        settings
            .find(CFString::from_static_string(name))
            .map(|v| v.clone())
    };
    let number = |name| value(name)?.downcast::<CFNumber>()?.to_i32();
    ["HTTPS", "HTTP"].into_iter().find_map(|kind| {
        let [enable, host, port] = match kind {
            "HTTPS" => ["HTTPSEnable", "HTTPSProxy", "HTTPSPort"],
            _ => ["HTTPEnable", "HTTPProxy", "HTTPPort"],
        };
        if number(enable)? == 0 {
            return None;
        }
        let host = value(host)?.downcast::<CFString>()?;
        Some(format!("http://{host}:{}", number(port)?))
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_windows_writes_it() {
        for (setting, expected) in [
            ("192.168.1.2:7890", Some("http://192.168.1.2:7890")),
            ("http://192.168.1.2:7890", Some("http://192.168.1.2:7890")),
            ("http=a:1;https=b:2;socks=c:3", Some("http://b:2")),
            ("http=a:1", Some("http://a:1")),
            ("socks=c:3", None),
            ("", None),
        ] {
            assert_eq!(parse(setting).as_deref(), expected, "{setting}");
        }
    }

    #[test]
    fn addresses_are_accepted() {
        let proxy = Proxy::new("http://192.168.1.2:7890").unwrap();
        assert_eq!((proxy.host(), proxy.port()), ("192.168.1.2", 7890));
    }
}
