use super::*;

type TestResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

async fn agent(
    io: tokio::io::DuplexStream,
    supports: bool,
    child: &str,
) -> TestResult<Vec<String>> {
    let (read, mut write) = tokio::io::split(io);
    let mut lines = BufReader::new(read).lines();
    let mut methods = Vec::new();
    while let Some(line) = lines.next_line().await? {
        let msg: Value = serde_json::from_str(&line)?;
        let id = msg.get("id").ok_or("missing id")?;
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .ok_or("missing method")?;
        methods.push(method.to_owned());
        let mut reply = serde_json::Map::new();
        reply.insert("jsonrpc".into(), json!("2.0"));
        reply.insert("id".into(), id.clone());
        match method {
            "initialize" => {
                let capabilities = if supports {
                    json!({"sessionCapabilities":{"fork":{}},"loadSession":true})
                } else {
                    json!({})
                };
                reply.insert(
                    "result".into(),
                    json!({"protocolVersion":1,"agentCapabilities":capabilities,"authMethods":[]}),
                );
            }
            "session/fork" => {
                assert_eq!(
                    msg.pointer("/params/sessionId").ok_or("missing session")?,
                    "parent"
                );
                assert_eq!(msg.pointer("/params/cwd").ok_or("missing cwd")?, "/");
                if child == "refuse" {
                    reply.insert("error".into(), json!({"code":-32603,"message":"refused"}));
                } else {
                    reply.insert("result".into(), json!({"sessionId":child}));
                }
            }
            "session/load" => {
                assert_eq!(
                    msg.pointer("/params/sessionId").ok_or("missing session")?,
                    "child"
                );
                reply.insert("result".into(), json!({}));
            }
            _ => break,
        }
        let reply = Value::Object(reply);
        write.write_all(format!("{reply}\n").as_bytes()).await?;
    }
    Ok(methods)
}

async fn attempt(
    launch: &mut Launch,
    start: Start,
    supported: bool,
    child: &'static str,
) -> TestResult<(Result<Opened, crate::Error>, Vec<String>)> {
    let (bridge, fake) = tokio::io::duplex(65536);
    let (_err, stderr) = tokio::io::duplex(16);
    let task = tokio::spawn(agent(fake, supported, child));
    let (read, write) = tokio::io::split(bridge);
    let result = talk(write, read, stderr, None, launch, async |acp| {
        acp.open(Path::new("/"), &start).await
    })
    .await;
    Ok((result, task.await??))
}

#[tokio::test]
async fn native_fork_then_wake_child() -> TestResult<()> {
    let mut launch = Launch {
        fork: Some("parent".into()),
        ..Launch::default()
    };
    let (result, calls) = attempt(&mut launch, Start::default(), true, "child").await?;
    assert_eq!(calls, ["initialize", "session/fork"]);
    let opened = result?;
    assert_eq!(opened.capabilities.fork, Some(true));
    assert_eq!(opened.id, "child");
    assert!(launch.fork.is_none());
    let wake = Start {
        session: opened.id,
        resumed: true,
        deliver: None,
    };
    let (result, calls) = attempt(&mut launch, wake, true, "child").await?;
    assert_eq!(calls, ["initialize", "session/load"]);
    assert_eq!(result?.id, "child");
    Ok(())
}

#[tokio::test]
async fn native_fork_fails_closed() -> TestResult<()> {
    for (supported, id) in [
        (false, "child"),
        (true, "parent"),
        (true, ""),
        (true, "refuse"),
    ] {
        let mut launch = Launch {
            fork: Some("parent".into()),
            ..Launch::default()
        };
        let (result, calls) = attempt(&mut launch, Start::default(), supported, id).await?;
        assert!(result.is_err());
        if supported {
            assert_eq!(calls, ["initialize", "session/fork"]);
        } else {
            assert_eq!(calls, ["initialize"]);
        }
    }
    Ok(())
}
