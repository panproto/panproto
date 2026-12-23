# Verify a release

Use this page to check an archive downloaded from a [GitHub release](https://github.com/panproto/panproto/releases). The checks differ between the CLI archives and the C library archives.

## Check a CLI archive

The `schema` and `git-remote-panproto` archives each have a `.sha256` file beside them. They are not listed in `SHA256SUMS` and carry no attestation.

```sh
gh release download v0.79.0 --repo panproto/panproto \
  --pattern 'panproto-cli-aarch64-apple-darwin.tar.xz*'
shasum -a 256 -c panproto-cli-aarch64-apple-darwin.tar.xz.sha256
```

The shell installer compares checksums itself.

## Check a C library archive

The `panproto-c` archives, their XCFrameworks, and the bill of materials are listed in `SHA256SUMS`:

```sh
gh release download v0.79.0 --repo panproto/panproto \
  --pattern 'panproto-c-aarch64-apple-darwin.tar.gz' --pattern SHA256SUMS
shasum -a 256 -c --ignore-missing SHA256SUMS
```

`--ignore-missing` skips the files you did not download.

A checksum published beside a file shows that the download is intact. An attestation also records the repository, workflow, and commit that built the file, and is signed by the workflow's identity. Check it with GitHub CLI 2.49 or later:

```sh
gh attestation verify panproto-c-aarch64-apple-darwin.tar.gz --repo panproto/panproto
```

## List the C library's dependencies

`panproto-c.cdx.json` is a [CycloneDX](https://cyclonedx.org/) bill of materials for the C library:

```sh
gh release download v0.79.0 --repo panproto/panproto --pattern panproto-c.cdx.json
jq -r '.components[] | "\(.name) \(.version)"' panproto-c.cdx.json | sort
```

## Registry packages

The crates, wheels, and npm packages are published through OIDC Trusted Publishing, so each registry records the workflow that published a version. For npm packages, `npm audit signatures` checks the provenance. The Swift package pins the checksum of its XCFramework, and SwiftPM refuses a download that does not match.
