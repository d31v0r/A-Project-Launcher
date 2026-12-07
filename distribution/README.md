# A-Project Distribution repository template

Copy the example files from this folder into a separate public GitHub repository:

- `catalog/index.example.json` → `catalog/index.json`
- `manifests/main.example.json` → `manifests/main.json`
- `manifests/technical.example.json` → `manifests/technical.json`

Replace the `OWNER` placeholders, publish the real mod/config files as release assets, and replace every example SHA-256 with the hash of the exact uploaded file. The launcher accepts only public HTTPS URLs.

Set the launcher catalog URL to:

`https://raw.githubusercontent.com/OWNER/A-Project-Distribution/main/catalog/index.json`

The launcher updater's `latest.json` is generated and uploaded by `.github/workflows/release.yml` in the launcher repository when a `v*` tag is pushed. See the root README for signing-key setup.
