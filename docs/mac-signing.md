# macOS signing

Ad-hoc signing gives every build a different code directory hash. macOS keys
Accessibility and Screen Recording grants to the designated requirement, so an
ad-hoc app loses both grants on every rebuild.

A self-signed code-signing certificate keeps the designated requirement stable:
`identifier "com.lalocornejo.meshlink.mac" and certificate root = H"..."`.

## Create the local identity

The certificate lives in the login keychain. The key and certificate files stay
in `~/Library/Application Support/meshlink-signing/` and never enter the repo.

```sh
DIR="$HOME/Library/Application Support/meshlink-signing"
mkdir -p "$DIR"
cd "$DIR"
openssl req -x509 -newkey rsa:2048 -sha256 -days 3650 -nodes \
  -keyout meshlink-local.key -out meshlink-local.crt \
  -subj "/CN=meshlink-local/O=Lalo Cornejo/C=CL" \
  -addext "basicConstraints=critical,CA:false" \
  -addext "keyUsage=critical,digitalSignature" \
  -addext "extendedKeyUsage=critical,codeSigning"
openssl pkcs12 -export -inkey meshlink-local.key -in meshlink-local.crt \
  -out meshlink-local.p12 -passout pass:meshlink -name "meshlink-local"
security import meshlink-local.p12 \
  -k "$HOME/Library/Keychains/login.keychain-db" -P meshlink \
  -T /usr/bin/codesign -T /usr/bin/security
security add-trusted-cert -r trustRoot -p codeSign \
  -k "$HOME/Library/Keychains/login.keychain-db" meshlink-local.crt
security find-identity -v -p codesigning
```

The last command must list `"meshlink-local"`.

The first signed build may show a keychain prompt for `codesign`. Choose
**Always Allow** so later builds sign without a prompt.

## Build and install

```sh
./apple/mac/scripts/build-install.sh
```

The script signs with `meshlink-local` when present and falls back to ad-hoc with
a warning. Override the name with `MESHLINK_SIGN_IDENTITY`.

## Package a DMG

```sh
./apple/mac/scripts/package-dmg.sh
```

The DMG lands in `apple/mac/dist/`. It contains the app and an `Applications`
symlink. The app is signed but not notarized because this is a local identity.
Gatekeeper still asks for confirmation on another Mac.

## Remove the identity

```sh
security delete-identity -c "meshlink-local" \
  "$HOME/Library/Keychains/login.keychain-db"
rm -rf "$HOME/Library/Application Support/meshlink-signing"
```
