### Downloads

| File | System |
| --- | --- |
| `SauceEQ-<version>-linux-x86_64.tar.gz` | Linux, x86_64 |
| `SauceEQ-<version>-windows-x86_64.zip` | Windows, x86_64 — **untested** |
| `SauceEQ-<version>-macos-universal.zip` | macOS, Intel and Apple silicon (one universal build) — **untested**, unsigned |

Each archive holds `SauceEQ.clap` and `SauceEQ.vst3`; its `.sha256` file checks the download
(`sha256sum -c <file>.sha256`, or `shasum -a 256 -c` on macOS).

**Windows and macOS builds are untested.** They are built and their tests run automatically, but no
one has yet tried them in a host. Reports are welcome — please open an issue.

**macOS builds are unsigned and not notarized**, so macOS blocks them the first time. To open them,
either:

- right-click (or Control-click) the plug-in in Finder, choose **Open**, then **Open** again; or
- in Terminal, remove the quarantine flag from the copied bundles:
  `xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/SauceEQ.clap ~/Library/Audio/Plug-Ins/VST3/SauceEQ.vst3`

**Install:** copy `SauceEQ.clap` and `SauceEQ.vst3` to your plug-in folders — Linux `~/.clap` and
`~/.vst3`; Windows `C:\Program Files\Common Files\CLAP` and `C:\Program Files\Common Files\VST3`;
macOS `~/Library/Audio/Plug-Ins/CLAP` and `~/Library/Audio/Plug-Ins/VST3`.
