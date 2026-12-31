# Shipping LOQ-Verse for Windows x64

## 1. Prepare the release

Treat Early Access LOQVerse 0.1 (MSI build 0.7.1) as a hardware preview. The local package is unsigned and build-only. No test run, hardware validation, upload or signing is implied by an MSI compiling.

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
- Do not describe the following as supported in this preview. Forced process termination for GPU shutdown, boot logo/EFI writes, arbitrary firmware Fn remapping, firmware-wide Fn+R exclusions, continuous brightness synchronization, localization, light theme, acrylic, alternate renderers and automatic update installation are outside the implemented set. The CLI is read-only. Fn assignments depend on supported Lenovo events. Verify each event and Smart Fn Lock restoration on the test model. Verify GPU mode readback, restart behavior and offset reset with the installed NVIDIA driver before claiming support. Integrated-only mode requests a firmware policy and does not forcibly shut down GPU applications.

## 4. Create a repository

Start from the source folder containing Cargo.toml. Run these commands once. Use an empty repository. If you created one on the website, skip gh repo create and add its URL with git remote add origin instead. Set your Git author identity if Git asks for it.

```powershell
gh auth login
$owner = gh api user --jq .login
$repo = "$owner/LOQ-Verse"
git init -b main
git add -- .gitignore Cargo.toml Cargo.lock build.rs src assets fonts installer third_party COPYING README.md RELEASE.md THIRD_PARTY.md demo.cmd
git status --short
git diff --cached --stat
git diff --cached --check
```

After reviewing the staged contents and distribution rights, create a private repository first.

```powershell
git commit -m "Prepare LOQ-Verse Windows preview"
gh repo create $repo --private --source . --remote origin --push
```

## 5. Draft the release

Rebuild from the exact committed version before tagging. The public repository tag provides corresponding source. Keep it available alongside the release binaries. Do not publish a different commit from the build.

```powershell
$v = (cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json).packages[0].version
$dir = "dist\Early-Access-LOQVerse-0.1-x64"
$file = "$dir\Early-Access-LOQVerse-0.1-x64.msi"
Get-AuthenticodeSignature $file | Format-List Status,SignerCertificate
Get-FileHash $file -Algorithm SHA256
Get-Content "$dir\SHA256SUMS.txt"
git status --short
git tag -a "v$v" -m "LOQ-Verse $v"
git push origin "v$v"
gh release create "v$v" $file "$dir\SHA256SUMS.txt" --verify-tag --draft --prerelease --title "LOQ-Verse $v preview" --notes "Experimental Windows x64 build. Read README and RELEASE before installing."
gh repo view --web
```

Review the draft under Releases. Add tested configurations, known issues, the signature status, administrator requirement, rollback instructions and a link to the tagged source. Check the hash and attached files. When ready for public access, review GitHub repository visibility settings and change the repository to public. Publish the draft as a prerelease. Mark a later validated build stable by releasing it without the prerelease flag. Do not silently replace a published installer.

For later releases commit the version changes and push main before creating the next tag. Use [GitHub repository creation](https://cli.github.com/manual/gh_repo_create) and [release management](https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository?tool=cli) for alternate workflows.

## 6. Configure update checks

After a public repository exists, enter the actual owner/repository in Settings. Choose All releases to see a preview. Stable selects published non-prereleases. Beta includes tags containing beta. Check now retrieves public release metadata, and View releases opens GitHub in the default browser. Manual is the default. Daily and weekly check at startup when due. Downloads and installation require user action. No account or GitHub token is stored in the app.
