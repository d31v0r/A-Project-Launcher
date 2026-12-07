use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};
use rand_core::OsRng;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(error) = run() {
        eprintln!("ERROR: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        print_usage();
        return Err("A command is required".into());
    };

    match command {
        "keygen" => {
            if args.len() != 3 {
                print_usage();
                return Err("keygen requires <private-key-file> <public-key-file>".into());
            }
            generate_keypair(Path::new(&args[1]), Path::new(&args[2]))?;
        }
        "sign" => {
            if args.len() != 3 {
                print_usage();
                return Err("sign requires <private-key-file> <json-file>".into());
            }
            sign_file(Path::new(&args[1]), Path::new(&args[2]))?;
        }
        "verify" => {
            if args.len() != 3 {
                print_usage();
                return Err("verify requires <public-key-file> <json-file>".into());
            }
            verify_file(Path::new(&args[1]), Path::new(&args[2]))?;
        }
        _ => {
            print_usage();
            return Err(format!("Unknown command: {command}").into());
        }
    }

    Ok(())
}

fn generate_keypair(private_path: &Path, public_path: &Path) -> Result<(), Box<dyn Error>> {
    if private_path == public_path {
        return Err("Private and public key paths must be different.".into());
    }
    if private_path.exists() || public_path.exists() {
        return Err("Refusing to overwrite an existing key file. Choose new paths or back up/remove the old files deliberately.".into());
    }

    if let Some(parent) = private_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(parent) = public_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut rng = OsRng;
    let signing_key = SigningKey::generate(&mut rng);
    let private_hex = encode_hex(&signing_key.to_bytes());
    let public_hex = encode_hex(&signing_key.verifying_key().to_bytes());

    fs::write(private_path, format!("{private_hex}\n"))?;
    fs::write(public_path, format!("{public_hex}\n"))?;

    // On Unix, ensure the private key is owner-readable/writable only. Windows
    // inherits the ACL of the parent directory (use a protected user profile dir).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(private_path, fs::Permissions::from_mode(0o600))?;
    }

    println!("Created Distribution Ed25519 key pair.");
    println!("Private key: {}", private_path.display());
    println!("Public key:  {}", public_path.display());
    println!("The private key must stay outside Git repositories and must never be shared.");
    println!("Public key hex (safe to place in GitHub Repository Variables):\n{public_hex}");
    Ok(())
}

fn sign_file(private_path: &Path, json_path: &Path) -> Result<(), Box<dyn Error>> {
    let signing_key = load_signing_key(private_path)?;
    let payload = fs::read(json_path)?;
    let signature = signing_key.sign(&payload);
    let signature_path = signature_path_for(json_path);
    fs::write(
        &signature_path,
        format!("{}\n", encode_hex(&signature.to_bytes())),
    )?;
    println!("Signed {}", json_path.display());
    println!("Signature: {}", signature_path.display());
    Ok(())
}

fn verify_file(public_path: &Path, json_path: &Path) -> Result<(), Box<dyn Error>> {
    let public_hex = fs::read_to_string(public_path)?;
    let public_bytes = decode_hex::<32>(&public_hex)?;
    let public_key = VerifyingKey::from_bytes(&public_bytes)?;
    let payload = fs::read(json_path)?;
    let signature_path = signature_path_for(json_path);
    let signature_hex = fs::read_to_string(&signature_path)?;
    let signature_bytes = decode_hex::<64>(&signature_hex)?;
    let signature = ed25519_dalek::Signature::from_bytes(&signature_bytes);
    public_key.verify(&payload, &signature)?;
    println!("OK: {} has a valid Ed25519 signature.", json_path.display());
    Ok(())
}

fn load_signing_key(path: &Path) -> Result<SigningKey, Box<dyn Error>> {
    let private_hex = fs::read_to_string(path)?;
    let private_bytes = decode_hex::<32>(&private_hex)?;
    Ok(SigningKey::from_bytes(&private_bytes))
}

fn signature_path_for(json_path: &Path) -> PathBuf {
    let mut name = json_path.as_os_str().to_os_string();
    name.push(".sig");
    PathBuf::from(name)
}

fn decode_hex<const N: usize>(text: &str) -> Result<[u8; N], Box<dyn Error>> {
    let value = text.trim();
    if value.len() != N * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("Expected exactly {} hexadecimal characters.", N * 2).into());
    }
    let mut bytes = [0_u8; N];
    for (index, slot) in bytes.iter_mut().enumerate() {
        let offset = index * 2;
        *slot = u8::from_str_radix(&value[offset..offset + 2], 16)?;
    }
    Ok(bytes)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn print_usage() {
    eprintln!(
        "Usage:\n  aproject-distribution-sign keygen <private-key-file> <public-key-file>\n  aproject-distribution-sign sign <private-key-file> <json-file>\n  aproject-distribution-sign verify <public-key-file> <json-file>"
    );
}

#[cfg(test)]
mod tests {
    use super::{generate_keypair, sign_file, verify_file};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn keygen_sign_and_verify_round_trip() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("aproject-sign-test-{stamp}"));
        fs::create_dir_all(&root).expect("test directory should be created");

        let private_key = root.join("distribution.private");
        let public_key = root.join("distribution.public");
        let json_file = root.join("main.json");
        fs::write(&json_file, b"{\"schema_version\":1}\n").expect("test JSON should be written");

        generate_keypair(&private_key, &public_key).expect("key pair should be generated");
        sign_file(&private_key, &json_file).expect("JSON should be signed");
        verify_file(&public_key, &json_file).expect("signature should verify");

        let mut modified = fs::read(&json_file).expect("test JSON should be readable");
        modified.push(b' ');
        fs::write(&json_file, modified).expect("modified JSON should be written");
        assert!(verify_file(&public_key, &json_file).is_err());

        fs::remove_dir_all(root).expect("test directory should be removed");
    }
}
