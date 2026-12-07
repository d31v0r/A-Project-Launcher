# A-Project Distribution repository template

The launcher 0.5.0 requires Ed25519 detached signatures for the remote catalog and every build manifest.

Copy the examples into a separate public GitHub repository:

- `catalog/index.example.json` → `catalog/index.json`
- `manifests/main.example.json` → `manifests/main.json`
- `manifests/technical.example.json` → `manifests/technical.json`

Replace `OWNER`, publish the real mod/config files, and calculate the SHA-256 hash of every exact uploaded file. Then sign the final JSON files using `tools/sign-distribution.ps1` from the launcher source repository. The script creates adjacent `.sig` files:

- `catalog/index.json.sig`
- `manifests/main.json.sig`
- `manifests/technical.json.sig`

Commit each JSON together with its matching `.sig` sidecar. Any later JSON change invalidates its old signature and requires re-signing.

The Distribution private key must remain outside all repositories. Only the public key is embedded in the launcher through the repository variable `APROJECT_DISTRIBUTION_PUBLIC_KEY`.

Catalog URL:

`https://raw.githubusercontent.com/OWNER/A-Project-Distribution/main/catalog/index.json`

Do not remove the `.sig` sidecars: signed metadata verification is mandatory in launcher 0.5.0 and newer.
