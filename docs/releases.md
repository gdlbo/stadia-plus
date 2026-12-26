# Releases

Releases are built and published manually from GitHub Actions. Nothing is
released automatically on push.

## Cutting a release

1. Open **Actions → Release → Run workflow** in the repository
2. Enter the version, for example `0.2.0` (a leading `v` is optional)
3. Optionally mark it as a pre-release or a draft, and add highlights for
   the release notes
4. Run the workflow

The workflow fails early if the version is malformed or the `v<version>`
tag already exists. It then builds and tests, in parallel:

- Desktop app and CLI for Windows (`.zip`) and Linux (`.tar.gz`, with udev
  rules)
- Android release APKs for `arm64-v8a` and `armeabi-v7a`
- Firmware image (`.bin` with `.bin.sha256` and `.json` beside it)

When every build passes, it publishes a GitHub release tagged
`v<version>` at the commit the workflow ran on, with all of the above plus
a `SHA256SUMS.txt` covering every asset. If any build fails, no release is
created.

## Release notes

The notes are generated, not written by hand:

- A downloads table naming every asset
- Install steps and the use-at-your-own-risk warning
- Optional highlights entered when starting the workflow
- GitHub's generated changelog for the pull requests merged since the
  previous release, grouped by the categories in `.github/release.yml`

## Notes

- The Android release APK is signed with a debug key until a release
  signing key is configured, so Android may warn about it on install
- Asset names carry the release version; the version shown inside the apps
  still comes from the build commit
- The web app is not part of a release — it deploys from `main` to
  GitHub Pages
