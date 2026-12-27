use pandect::{FixedProxySettings, PrivateNameSettings};

use super::*;

async fn way(settings: &NetworkSettings, url: &str) -> Result<String, WireError> {
    let Some(proxies) = network_choice(settings).proxies else {
        return Ok("direct".to_owned());
    };
    let hops = proxies.hops(&Url::parse(url).unwrap()).await?;
    let hops = hops.iter().map(|hop| match hop {
        Hop::Direct => "direct".to_owned(),
        Hop::Proxy(proxy) => format!("{:?} {proxy}", proxy.kind).to_lowercase(),
    });
    Ok(hops.collect::<Vec<_>>().join(", "))
}

fn fixed(address: &str, for_https: &str, except: &str) -> NetworkSettings {
    NetworkSettings {
        proxy: ProxyChoice::Fixed,
        fixed: FixedProxySettings {
            address: address.into(),
            for_https: for_https.into(),
            except: except.into(),
        },
        ..NetworkSettings::default()
    }
}

#[tokio::test]
async fn nothing_chosen_follows_the_computer_and_none_goes_direct() {
    let usual = network_choice(&NetworkSettings::default());
    assert!(usual.proxies.is_some() && usual.names.is_none() && !usual.offline);
    let none = NetworkSettings {
        proxy: ProxyChoice::None,
        offline: true,
        ..NetworkSettings::default()
    };
    let none = network_choice(&none);
    assert!(none.proxies.is_none() && none.names.is_none() && none.offline);
}

#[tokio::test]
async fn a_typed_proxy_covers_everything_but_its_exceptions() {
    let one = fixed("proxy.example:3128", "", "*.meadow.example, 10.0.0.0/8");
    let two = fixed("proxy.example:3128", "socks5://other.example", "");
    for (settings, url, expected) in [
        (&one, "http://tree.example/", "http proxy.example:3128"),
        (&one, "https://tree.example/", "http proxy.example:3128"),
        (&one, "https://a.meadow.example/", "direct"),
        (&one, "http://10.1.2.3/", "direct"),
        (&two, "http://tree.example/", "http proxy.example:3128"),
        (&two, "https://tree.example/", "socks5 other.example:1080"),
    ] {
        assert_eq!(way(settings, url).await.unwrap(), expected, "{url}");
    }
}

#[tokio::test]
async fn an_address_that_cannot_be_read_stops_loads_and_names_itself() {
    let expected = |text: &str| WireError::Proxy(text.to_owned(), ProxyFault::Unreadable);
    let url = "http://tree.example/";
    let faults = [
        (fixed("a b", "", ""), expected("\"a b\"")),
        (fixed("", "", ""), expected("\"\"")),
        (fixed("proxy.example", "c d", ""), expected("\"c d\"")),
    ];
    for (settings, fault) in faults {
        assert_eq!(way(&settings, url).await, Err(fault));
    }
    let names = NetworkSettings {
        names: PrivateNameSettings {
            on: true,
            service: "http://names.example/dns-query".into(),
            or_system: true,
        },
        ..NetworkSettings::default()
    };
    let names = network_choice(&names).names.unwrap();
    assert_eq!(
        names.addresses("tree.example").await,
        Err(WireError::NamesSilent(
            "\"http://names.example/dns-query\"".to_owned()
        ))
    );
}

#[cfg(feature = "proxy-script")]
#[tokio::test]
async fn a_script_decides_and_a_broken_one_goes_direct_only_when_allowed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("proxy.pac");
    let settings = |address: &str, or_direct| NetworkSettings {
        proxy: ProxyChoice::Script,
        script: pandect::ProxyScriptSettings {
            address: address.into(),
            or_direct,
        },
        ..NetworkSettings::default()
    };
    let place = path.to_str().unwrap();
    let text = "function FindProxyForURL(url, host) {\
                return host == 'tree.example' ? 'PROXY proxy.example:3128; DIRECT' : 'DIRECT' }";
    std::fs::write(&path, text).unwrap();
    let chosen = settings(place, false);
    assert_eq!(
        way(&chosen, "http://tree.example/").await.unwrap(),
        "http proxy.example:3128, direct"
    );
    assert_eq!(way(&chosen, "http://b.example/").await.unwrap(), "direct");

    std::fs::write(&path, "function FindProxyForURL(").unwrap();
    for address in [place, "proxy.pac"] {
        let refused = way(&settings(address, false), "http://tree.example/").await;
        assert!(
            matches!(refused, Err(WireError::ProxyScript(_))),
            "{refused:?}"
        );
        let direct = way(&settings(address, true), "http://tree.example/").await;
        assert_eq!(direct.unwrap(), "direct");
    }
}

#[test]
fn addresses_are_read_the_way_people_have_them() {
    for (text, expected) in [
        (
            "https://names.example/dns-query{?dns}",
            Some("https://names.example/dns-query"),
        ),
        (" names.example ", Some("https://names.example/dns-query")),
        ("names.example/lookup", Some("https://names.example/lookup")),
        (
            "http://127.0.0.1:8053/dns-query",
            Some("http://127.0.0.1:8053/dns-query"),
        ),
        ("http://names.example/dns-query", None),
        ("", None),
    ] {
        let read = read_name_service(text);
        assert_eq!(read.as_ref().map(Url::as_str), expected, "{text}");
    }
    let script = "http://wpad.example/proxy.pac";
    assert_eq!(read_proxy_script(script).unwrap().as_str(), script);
    let path = std::env::temp_dir().join("proxy.pac");
    assert_eq!(
        read_proxy_script(path.to_str().unwrap()),
        Url::from_file_path(&path).ok()
    );
    for text in ["proxy.pac", "wpad.example/proxy.pac", "data:,", ""] {
        assert_eq!(read_proxy_script(text), None, "{text}");
    }
}
