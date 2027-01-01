//! The Hyperion device and the Rust tools are two halves of one protocol.
//! These check that they agree, and how a device is chosen, against stand-ins.

use empedokles::max::{ADAPTER, client::MaxClient};
use empedokles::tools;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

/// A stand-in Hyperion device that echoes commands. Returns its port.
async fn device(track: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            stream.read_line(&mut line).await.unwrap();
            let request: Value = serde_json::from_str(&line).unwrap();
            let reply = match request["type"].as_str().unwrap() {
                "get_info" => json!({ "status": "success", "result":
                    { "hyperion": "1.0.0", "track": track, "kind": "audio_effect",
                      "detached": track.starts_with("Old") } }),
                "hang_up" => continue,
                "edit_patch" => json!({ "status": "error", "message": "there is no object with the id \"x\"" }),
                other => json!({ "status": "success", "result": { "ran": other, "params": request["params"] } }),
            };
            stream.get_mut().write_all(format!("{reply}\n").as_bytes()).await.unwrap();
        }
    });
    port
}

async fn unused_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port()
}

#[tokio::test]
async fn the_only_device_is_used_without_naming_it() {
    let port = device("Pad").await;
    let client = MaxClient::with_ports(vec![unused_port().await, port]);
    let found = client.device(None).await.unwrap();
    assert_eq!(found["port"], port);

    let reply = client.send(&found, "get_patch", &json!({ "values": true })).await.unwrap();
    assert_eq!(reply, json!({ "ran": "get_patch", "params": { "values": true } }));
}

#[tokio::test]
async fn several_devices_have_to_be_told_apart() {
    let (pad, bass) = (device("Pad").await, device("Bass").await);
    let client = MaxClient::with_ports(vec![pad, bass]);

    let error = client.device(None).await.unwrap_err().to_string();
    assert!(error.contains("Pad") && error.contains("Bass"), "{error}");
    assert_eq!(client.device(Some("Bass")).await.unwrap()["port"], bass);
    assert_eq!(client.device(Some(&pad.to_string())).await.unwrap()["port"], pad);
    assert!(client.device(Some("Lead")).await.unwrap_err().to_string().contains("Lead"));
}

#[tokio::test]
async fn a_detached_copy_is_used_only_by_port() {
    let (old, new) = (device("Old pad").await, device("Pad").await);
    let client = MaxClient::with_ports(vec![old, new]);
    assert_eq!(client.device(None).await.unwrap()["port"], new);
    assert!(client.device(Some("Old pad")).await.unwrap_err().to_string().contains("detached"));
    assert_eq!(client.device(Some(&old.to_string())).await.unwrap()["port"], old);

    let alone = MaxClient::with_ports(vec![old]);
    assert!(alone.device(None).await.unwrap_err().to_string().contains("pass `device`"));
}

#[tokio::test]
async fn failures_say_what_to_do() {
    let none = MaxClient::with_ports(vec![unused_port().await]);
    assert!(none.device(None).await.unwrap_err().to_string().contains("load_device"));

    let client = MaxClient::with_ports(vec![device("Pad").await]);
    let found = client.device(None).await.unwrap();
    let refused = client.send(&found, "edit_patch", &json!({})).await.unwrap_err();
    assert_eq!(refused.to_string(), "there is no object with the id \"x\"");
    assert!(client.send(&found, "hang_up", &json!({})).await.unwrap_err().to_string().contains("closed"));
}

#[test]
fn the_adapter_handles_every_command_the_server_sends() {
    let table = ADAPTER.split_once("const commands = {").expect("hyperion.js has a command table").1;
    for command in [
        "get_info", "get_patch", "build_patch", "load_patch", "edit_patch", "send_message",
    ] {
        assert!(table.contains(&format!("\n  {command}(")), "hyperion.js does not handle `{command}`");
    }
}

#[test]
fn the_adapter_reads_every_argument_the_tools_take() {
    for tool in tools::all().iter().filter(|t| t.group == "max") {
        if !["max_read", "max_build", "max_edit", "max_send"].contains(&tool.name) {
            continue;
        }
        for arg in tool.args.iter().filter(|a| a.name != "device") {
            let direct = ADAPTER.contains(&format!("params.{}", arg.name));
            let option = ADAPTER.contains(&format!("options.{}", arg.name));
            assert!(direct || option, "hyperion.js ignores `{}` of `{}`", arg.name, tool.name);
        }
    }
}
