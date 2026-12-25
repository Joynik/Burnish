//! Verify the exact UTF-8 manifest bytes with a separately provisioned public key.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub kind: String,
    pub id: String,
    pub version: String,
    pub issuer: String,
    pub api: u32,
    pub data: Value,
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
pub fn verify(root: &Path, text: &str) -> Result<Manifest> {
    ensure!(text.len() <= 10 * 1024 * 1024, "package too large");
    let envelope: Envelope = serde_json::from_str(text)?;
    let manifest: Manifest = serde_json::from_str(&envelope.payload)?;
    ensure!(
        manifest.api == 1 && identifier(&manifest.id) && identifier(&manifest.issuer),
        "invalid ID or unsupported package API"
    );
    ensure!(
        matches!(
            manifest.kind.as_str(),
            "catalog" | "locale" | "parser" | "tool"
        ),
        "unknown package type"
    );
    ensure!(
        manifest.version.split('.').count() == 3
            && manifest
                .version
                .split('.')
                .all(|n| n.parse::<u32>().is_ok()),
        "expected a three-part package version"
    );
    let keys = root.join("publishers");
    let key = keys.join(format!("{}.pem", manifest.issuer));
    ensure!(
        !keys.is_symlink() && !key.is_symlink() && key.is_file() && key.metadata()?.len() < 16384,
        "publisher key is not trusted"
    );
    let sig = envelope.signature;
    ensure!(
        (2..=4096).contains(&sig.len())
            && sig.len().is_multiple_of(2)
            && sig.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid signature encoding"
    );
    let bytes = (0..sig.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&sig[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()?;
    let temp = tempfile::tempdir_in(root)?;
    let signature = temp.path().join("signature");
    let payload = temp.path().join("manifest");
    fs::write(&signature, bytes)?;
    fs::write(&payload, envelope.payload)?;
    let out = Command::new("/usr/bin/openssl")
        .env_clear()
        .args(["dgst", "-sha256", "-verify"])
        .arg(key)
        .arg("-signature")
        .arg(signature)
        .arg(payload)
        .output()?;
    ensure!(out.status.success(), "package signature rejected");
    Ok(manifest)
}

// Active data and rollback state move together in a single atomic replacement.
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Slot {
    pub active: Option<String>,
    pub previous: Option<String>,
}
fn path(root: &Path, kind: &str, id: &str) -> Result<PathBuf> {
    ensure!(identifier(id) && identifier(kind), "invalid package path");
    let dir = root.join("packages");
    ensure!(!dir.is_symlink(), "invalid package directory");
    let path = dir.join(format!("{kind}-{id}.json"));
    ensure!(!path.is_symlink(), "invalid package file");
    Ok(path)
}
pub fn slot(root: &Path, kind: &str, id: &str) -> Result<Slot> {
    let file = path(root, kind, id)?;
    if !file.try_exists()? {
        return Ok(Slot::default());
    }
    ensure!(
        file.metadata()?.len() <= 48 * 1024 * 1024,
        "invalid package size"
    );
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}
pub fn checked(root: &Path, kind: &str, id: &str, text: &str) -> Result<Manifest> {
    let pack = verify(root, text)?;
    ensure!(
        pack.kind == kind && pack.id == id,
        "package identity mismatch"
    );
    Ok(pack)
}
pub fn change<F>(
    root: &Path,
    kind: &str,
    id: &str,
    prepare: impl FnOnce() -> Result<Option<String>>,
    validate: F,
) -> Result<Value>
where
    F: FnOnce(Option<&str>) -> Result<Value>,
{
    let file = path(root, kind, id)?;
    let dir = file.parent().context("package directory")?;
    fs::create_dir_all(dir)?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("update.lock"))?;
    lock.try_lock()?;
    let text = prepare()?;
    let old = slot(root, kind, id)?;
    ensure!(
        text.is_some() || old.active.is_some() || old.previous.is_some(),
        "no earlier revision"
    );
    let next = Slot {
        active: match text {
            Some(t) => Some(t),
            None => old.previous,
        },
        previous: old.active,
    };
    let result = validate(next.active.as_deref())?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    let bytes = serde_json::to_vec(&next)?;
    ensure!(bytes.len() <= 48 * 1024 * 1024, "package history too large");
    fs::write(tmp.path(), bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(file)?;
    Ok(result)
}
pub fn draft(root: &Path, kind: &str, id: &str, text: Option<&str>) -> Result<Value> {
    ensure!(matches!(kind, "tool" | "parser"), "expected tool or parser");
    let Some(text) = text else {
        return Ok(Value::Null);
    };
    let mut pack = checked(root, kind, id, text)?;
    let parser = if kind == "tool" {
        let mut tool: crate::custom::Tool = serde_json::from_value(pack.data)?;
        ensure!(!tool.executable.trim().is_empty(), "empty executable");
        tool.trusted = false;
        pack.data = serde_json::to_value(&tool)?;
        tool.parser
    } else {
        serde_json::from_value(pack.data.clone())?
    };
    ensure!(
        matches!(
            parser.format.as_str(),
            "text" | "json" | "jsonl" | "sarif" | "regex"
        ),
        "unknown parser"
    );
    if parser.format == "regex" {
        parser.parse("", id, root)?;
    }
    Ok(json!({"issuer":pack.issuer,"version":pack.version,"data":pack.data}))
}

#[cfg(test)]
pub(crate) fn fixture(root: &Path, kind: &str, id: &str, data: Value) -> String {
    let keys = root.join("publishers");
    fs::create_dir_all(&keys).unwrap();
    let private = root.join("test-private.pem");
    let run = |args: &[&str]| {
        let out = Command::new("/usr/bin/openssl")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        out.stdout
    };
    if !private.exists() {
        run(&[
            "ecparam",
            "-name",
            "prime256v1",
            "-genkey",
            "-noout",
            "-out",
            "test-private.pem",
        ]);
        run(&[
            "ec",
            "-in",
            "test-private.pem",
            "-pubout",
            "-out",
            "publishers/test.pem",
        ]);
    }
    let version = data["version"].as_str().unwrap_or("1.0.0");
    let payload =
        json!({"api":1,"issuer":"test","kind":kind,"id":id,"version":version,"data":data})
            .to_string();
    fs::write(root.join("test.json"), &payload).unwrap();
    let bytes = run(&["dgst", "-sha256", "-sign", "test-private.pem", "test.json"]);
    let mut signature = String::new();
    use std::fmt::Write;
    for byte in bytes {
        write!(signature, "{byte:02x}").unwrap();
    }
    json!({"payload":payload,"signature":signature}).to_string()
}

#[test]
fn rejects_substitution_unsigned_and_untrusted_input() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let text = fixture(
        root,
        "tool",
        "demo",
        json!({"executable":"demo","trusted":true,"parser":{"format":"text"}}),
    );
    let data = draft(root, "tool", "demo", Some(&text)).unwrap();
    assert_eq!(data["data"]["trusted"], false);
    assert!(draft(root, "tool", "demo", Some(&text.replace("demo", "other"))).is_err());
    assert!(draft(root, "parser", "demo", Some(&text)).is_err());
    assert!(verify(root, "{}").is_err());
    fs::remove_file(root.join("publishers/test.pem")).unwrap();
    assert!(verify(root, &text).is_err());
}

pub fn editor(root: &Path, request: &Value) -> Result<Value> {
    let kind = request["kind"].as_str().context("missing type")?;
    ensure!(matches!(kind, "tool" | "parser"), "invalid editor package");
    let id = request["id"].as_str().context("missing ID")?;
    let text = || request["text"].as_str().context("missing signed package");
    let validate = |value: Option<&str>| draft(root, kind, id, value);
    match request["action"].as_str() {
        Some("preview") => validate(Some(text()?)),
        Some("load") => validate(slot(root, kind, id)?.active.as_deref()),
        Some("install") => change(root, kind, id, || Ok(Some(text()?.to_owned())), validate),
        Some("rollback") => change(root, kind, id, || Ok(None), validate),
        _ => anyhow::bail!("unknown package action"),
    }
}

#[test]
fn independent_parser_updates_are_atomic() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let call = |action: &str, text: String| {
        editor(
            root,
            &json!({"action":action,"kind":"parser","id":"demo","text":text}),
        )
    };
    let sign = |format: &str| fixture(root, "parser", "demo", json!({"format":format}));
    call("install", sign("json")).unwrap();
    call("install", sign("jsonl")).unwrap();
    assert!(call("install", sign("unknown")).is_err());
    assert_eq!(
        call("load", String::new()).unwrap()["data"]["format"],
        "jsonl"
    );
    assert_eq!(
        call("rollback", String::new()).unwrap()["data"]["format"],
        "json"
    );
    assert!(slot(root, "tool", "demo").unwrap().active.is_none());
}
