# Shipping LOQ-Verse for Windows x64

## 1. Prepare the release

Early Access 0.2 uses MSI version 0.7.13 to upgrade 0.7.12. Keep the existing install folder and service name. MSI closes old dashboard processes before replacing files to avoid leaving rollback copies running.

1. Install stable Rust for x86_64-pc-windows-msvc, Visual Studio Build Tools with Desktop development with C++, the Windows SDK, Git and [GitHub CLI](https://cli.github.com/). Use an x64 Developer PowerShell from the project root. Verify `cargo --version`, `rustc -Vv`, `Get-Command cl,link,git,gh`.
2. Review COPYING, THIRD_PARTY.md, the fonts, the toolkit notice and dependency licenses. Confirm redistribution rights for the product photos and branding before uploading source or binaries. Replace or remove artwork you cannot distribute. Review the privileged helper and installer with another developer before a public release.
3. Update the public preview name in the WiX product, build script, UI and release filenames. Set the next three-part numeric version in Cargo.toml. Regenerate the package entry with `cargo check --offline` if dependencies are cached, or `cargo check` otherwise. Review Cargo.lock. Keep the WiX UpgradeCode stable. Use a new version for each public MSI.
4. Keep private files, code-signing keys, logs, reports, screenshots and the target and dist directories out of Git. Never put a signing key or token in a script or the repository.

## 2. Build and sign

GitHub can host unsigned assets. For public distribution, use a trusted Windows code-signing certificate with its private key available to SignTool. A self-signed certificate only helps machines that explicitly trust it. A valid signature establishes publisher identity but cannot guarantee the absence of reputation warnings.

Run the following in x64 Developer PowerShell for a local unsigned test package.

```powershell
cargo test --locked
.\installer\build.ps1
```

The packaging script also runs the locked tests. It downloads and verifies the pinned WiX archive, builds both release binaries, and generates the installer and checksum in the versioned dist folder. The Windows Installer service must be available. For a signed package, use the following instead.

```powershell
Get-Command signtool.exe
Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Select-Object Subject,Thumbprint,NotAfter,HasPrivateKey
$thumb = Read-Host 'Certificate thumbprint'
$tsa = Read-Host 'RFC 3161 timestamp URL from your certificate provider'
.\installer\build.ps1 -CertificateThumbprint $thumb -TimestampUrl $tsa
```

The script uses SHA-256 file and timestamp digests. It signs and verifies both EXEs before WiX packages them, then signs and verifies the MSI and hashes the final file. The /sha1 selector identifies the certificate. If your provider requires a cloud service or hardware token, configure its signing client first. A store-based signer may need different options for those providers. See [Microsoft SignTool](https://learn.microsoft.com/en-us/dotnet/framework/tools/signtool-exe). Never reuse a checksum from an earlier build.

## 3. Validate on hardware before distribution

- First run `cargo run --locked --release -- --demo`. Then quit the previous app from its tray, install the MSI, approve the administrator prompt for the service, and run the installed dashboard as a standard user. Development builds cannot access the installed helper.
- Record model, firmware version, GPU and lighting type without serial numbers. Cover a 15IRX9, an older LOQ with white backlight and an AMD model before claiming those configurations. Record pass, fail or unavailable for each feature. Unsupported controls must remain hidden or disabled. Inspect Diagnostics before and after restarts.
- Verify Home, sidebar, wallpaper, rapid Fn+Q changes, 100%, 125%, 150% scaling, maximize, tray reopen, quit, startup opt-out, idle GPU behavior, overlays, report export and backup recovery. Check idle power with GPU polling on and off.
- Compare the Windows drive to its actual disk and compare battery telemetry against Windows. Check that unplugging clears input watts. Compare AC readings only against an identified input sensor or a calibrated external meter, allowing for adapter conversion losses. A charging rate cannot verify adapter input.
- Record original settings. Try only supported changes on a test machine, one at a time. Check readback and restore the initial values. Verify display timeout recovery and restart requirements for graphics mode. Confirm service restoration before uninstall. Verify installing over the previous release and removing the app on a clean Windows user account. Verify the helper stops and is removed.
- Check Smart Fn Lock restoration, GPU mode readback, restart prompts and offset reset. Integrated-only mode requests a firmware change. It leaves running apps alone.

## 4. Prepare the tag

Run `gh auth login` if needed. Confirm that `git remote -v` points to Pahul70/LOQVerse and push the reviewed changes to main.

## 5. Draft the release

Rebuild from the exact committed version before tagging. The public repository tag provides corresponding source. Keep it available alongside the release binaries. Do not publish a different commit from the build.

```powershell
$v = (cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json).packages[0].version
$dir = "dist\$v\Early-Access-LOQVerse-0.2-x64"
$file = "$dir\Early-Access-LOQVerse-0.2-x64.msi"
Get-AuthenticodeSignature $file | Format-List Status,SignerCertificate
Get-FileHash $file -Algorithm SHA256
Get-Content "$dir\SHA256SUMS.txt"
git status --short
git tag -a "v$v" -m "LOQ-Verse $v"
git push origin "v$v"
gh release create "v$v" $file "$dir\SHA256SUMS.txt" --verify-tag --draft --prerelease --title "LOQ-Verse $v preview" --notes "Experimental Windows x64 build. Read README and RELEASE before installing."
gh repo view --web
```

Review the draft under Releases. Add tested configurations, known issues, the signature status, administrator requirement, rollback instructions and a link to the tagged source. Check the hash and attached files. Publish the draft as a prerelease. Mark a later validated build stable by releasing it without the prerelease flag. Do not silently replace a published installer.

For later releases commit the version changes and push main before creating the next tag. Use [GitHub repository creation](https://cli.github.com/manual/gh_repo_create) and [release management](https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository?tool=cli) for alternate workflows.

## 6. Configure update checks

Use the Cargo version as the release tag, for example `v0.7.13`. The Early Access title is independent of the version. Increase the patch number for each installer, including prereleases. Publish only after attaching the MSI and checksum. A push, a tag alone or a draft won't trigger notifications.

Settings → About defaults to daily checks of all public releases in Pahul70/LOQVerse. Stable excludes previews. Beta includes stable versions and beta tags such as `v0.8.0-beta.1`. All releases includes numeric tags marked as GitHub prereleases. The app compares semantic versions and ignores unversioned tags such as `EarlyAcess`. Test the public feed after publishing with `cargo test --locked public_release_feed -- --ignored --nocapture`.
