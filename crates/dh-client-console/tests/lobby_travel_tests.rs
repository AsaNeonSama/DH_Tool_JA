use std::mem::{offset_of, size_of};

use client_console::consts::patch::{
    DETOUR_UENGINE_HANDLE_OPEN_COMMAND, DETOUR_UENGINE_HANDLE_TRAVEL_COMMAND,
};
use client_console::{parse_open_network_target, OpenNetworkTarget, UeFString};

#[test]
fn uefstring_layout_matches_ue4_fstring_abi() {
    assert_eq!(size_of::<UeFString>(), 0x10);
    assert_eq!(offset_of!(UeFString, data), 0x00);
    assert_eq!(offset_of!(UeFString, num), 0x08);
    assert_eq!(offset_of!(UeFString, max), 0x0C);
}

#[test]
fn open_and_travel_detour_specs_have_sufficient_rip_independent_prologues() {
    assert!(DETOUR_UENGINE_HANDLE_OPEN_COMMAND.expected_prologue.len() >= 5);
    assert!(DETOUR_UENGINE_HANDLE_TRAVEL_COMMAND.expected_prologue.len() >= 5);
    assert_ne!(
        DETOUR_UENGINE_HANDLE_OPEN_COMMAND.rva,
        DETOUR_UENGINE_HANDLE_TRAVEL_COMMAND.rva
    );
}

#[test]
fn parses_ipv4_and_domain_host_port_targets_with_whitespace_quotes_and_options() {
    assert_eq!(
        parse_open_network_target("127.0.0.1:7895"),
        Some(OpenNetworkTarget {
            host: String::from("127.0.0.1"),
            port: 7895,
        })
    );
    assert_eq!(
        parse_open_network_target("   192.168.10.20:7777  \t "),
        Some(OpenNetworkTarget {
            host: String::from("192.168.10.20"),
            port: 7777,
        })
    );
    assert_eq!(
        parse_open_network_target("\"45.32.10.20:7896\""),
        Some(OpenNetworkTarget {
            host: String::from("45.32.10.20"),
            port: 7896,
        })
    );
    assert_eq!(
        parse_open_network_target("play.example-dh.jp:7895"),
        Some(OpenNetworkTarget {
            host: String::from("play.example-dh.jp"),
            port: 7895,
        })
    );
    assert_eq!(
        parse_open_network_target("127.0.0.1:7895?Name=Captain?Foo=a:b"),
        Some(OpenNetworkTarget {
            host: String::from("127.0.0.1"),
            port: 7895,
        })
    );
    assert_eq!(
        parse_open_network_target("dh.example.com:65535/Expanse_Persistent?opt=1"),
        Some(OpenNetworkTarget {
            host: String::from("dh.example.com"),
            port: 65535,
        })
    );
    assert_eq!(
        parse_open_network_target("127.0.0.1:1#portal extra_arg"),
        Some(OpenNetworkTarget {
            host: String::from("127.0.0.1"),
            port: 1,
        })
    );
    assert_eq!(
        parse_open_network_target("UNREAL://dh.example.com:7895?opt=1"),
        Some(OpenNetworkTarget {
            host: String::from("dh.example.com"),
            port: 7895,
        })
    );
}

#[test]
fn normalizes_localhost_and_allows_ipv4_mapped_ipv6_but_falls_through_pure_ipv6() {
    assert_eq!(
        parse_open_network_target("localhost:7895"),
        Some(OpenNetworkTarget {
            host: String::from("127.0.0.1"),
            port: 7895,
        })
    );
    assert_eq!(
        parse_open_network_target("LOCALHOST:7777?foo=1"),
        Some(OpenNetworkTarget {
            host: String::from("127.0.0.1"),
            port: 7777,
        })
    );
    // IPv4-mapped IPv6 contains `.` so vanilla `UDH_GameInstance::ConnectToURI` accepts it verbatim.
    assert_eq!(
        parse_open_network_target("[::ffff:127.0.0.1]:7895"),
        Some(OpenNetworkTarget {
            host: String::from("[::ffff:127.0.0.1]"),
            port: 7895,
        })
    );
    // Pure IPv6 has no `.`, so vanilla `ConnectToURI` rejects it as "Unknown address!";
    // falling through keeps direct vanilla `open` working.
    assert_eq!(parse_open_network_target("[::1]:7895"), None);
    assert_eq!(parse_open_network_target("[2001:db8::1]:7895"), None);
    assert_eq!(parse_open_network_target("[::ffff:127.0.0.1]"), None);
}

#[test]
fn ignores_local_maps_invalid_addresses_and_non_eos_uri_schemes() {
    let fallthrough_cases: [&str; 28] = [
        "",
        "   ",
        "Lobby",
        "MenuLobby",
        "MenuLobby?listen",
        "Expanse_Persistent",
        "Approach_Persistent",
        "Departure_Persistent",
        "TutorialMission",
        "/Game/Maps/Expanse_Persistent",
        "C:\\Maps\\Test.umap",
        "MenuLobby.MenuLobby",
        "127.0.0.1",
        "dh.example.com",
        "myserver:7895",
        ":7895",
        "127.0.0.1:",
        "127.0.0.1:0",
        "127.0.0.1:07895",
        "127.0.0.1:65536",
        "127.0.0.1:-1",
        "127.0.0.1:+7895",
        "127.0.0.1:abc",
        "999.1.2.3:7895",
        "1.2.3:7895",
        "STEAM:76561198000000000:ClientNetDriver:7777",
        "EOS:0002abcdef:GameNetDriver:7777",
        "http://127.0.0.1:7895",
    ];
    for input in fallthrough_cases {
        assert_eq!(
            parse_open_network_target(input),
            None,
            "expected fallthrough (None) for {input:?}"
        );
    }
}
