<p align="center">
  <img src="gui/mac/Design/AppIcon.png" width="128" height="128" alt="Phone Link app icon">
</p>

<h1 align="center">Phone Link for macOS / Linux</h1>

<p align="center">Your Android phone, on your macOS / Linux.</p>

<p align="center"><img src="docs/images/hero.png" alt="The Phone Link window with the notification list, and its Settings window"></p>

Connects through Microsoft's Link to Windows app on your phone. Runs on macOS and Linux.

Phone Link for macOS / Linux is an independent project and is neither affiliated with, nor
authorized, sponsored, or approved by, Microsoft Corporation.

## Features

- See your phone's notifications on macOS / Linux and reply to them. You choose which apps can send them.
- Read and send SMS, MMS and RCS messages.
- See your phone's recent calls, and place, answer, decline and end calls from macOS / Linux over
  Bluetooth. The call itself stays on your phone: you talk on the phone or a headset connected to it.
  Turn it on in Settings › Calls.
- Browse your phone's contacts and write to them.
- Browse recent photos.
- Mirror your phone's screen, or one app, in a window.
- Use your phone's camera as a webcam.
- Open your phone's storage in your file manager.
- Send files both ways. Files from your phone go to Downloads › Mobile Devices.
- Copy text or an image on one device and paste it on the other.
- Pause or skip what your phone is playing.
- See battery and signal, set Do Not Disturb or the ringer, ring your phone, or join its hotspot from
  the menu bar or system tray.
- Let your phone lock, sleep, restart or shut down your computer. To stop this, turn it off in Settings ›
  General.

<table>
  <tr>
    <td><img src="docs/images/notifications.png" alt="Notifications"></td>
    <td><img src="docs/images/messages.png" alt="Messages"></td>
  </tr>
  <tr>
    <td><img src="docs/images/calls.png" alt="Calls"></td>
    <td><img src="docs/images/contacts.png" alt="Contacts"></td>
  </tr>
  <tr>
    <td><img src="docs/images/incoming-call.png" alt="The incoming-call popup"></td>
    <td><img src="docs/images/call-window.png" alt="The call window"></td>
  </tr>
  <tr>
    <td><img src="docs/images/photos.png" alt="Photos"></td>
    <td><img src="docs/images/apps.png" alt="Apps"></td>
  </tr>
  <tr>
    <td><img src="docs/images/mirroring.png" alt="Phone screen and apps"></td>
    <td><img src="docs/images/camera.png" alt="The phone as a camera"></td>
  </tr>
</table>

The screenshots show the macOS app. The Linux app has the same sections in its own window;
[`gui/linux/README.md`](gui/linux/README.md) lists what differs there. More screenshots, including
Settings, are in [docs/screenshots.md](docs/screenshots.md).

## Differences from Windows

- You sign in to your Microsoft account in the app's own window.
- Your phone can't wake your computer or start a connection to it.
- On macOS, calls you place or answer stay on your phone. You talk and listen on the phone, not
  through the Mac's microphone and speakers, because macOS gives the app no voice link to the phone
  over Bluetooth. So there is no mute, hold, keypad or moving a call to the Mac. On Linux, calls you
  place or answer use the computer's microphone and speakers, as on Windows.
- Calls reach your computer only while Phone Link is open.
- In a phone screen window your Mac's keys work as on the Mac: Command-C, -V, -X, -A and -Z, Command
  and Option with the arrow keys and Delete, and Tab. Switching your Mac's input source (Caps Lock,
  Control-Space or the Globe key) switches the phone's input language too. On Linux, the keys go as from
  a Windows PC (Control-C copies, Alt is Alt), and Tab goes too.
- On macOS, a link in a message or a notification opens only when it is a web or an e-mail address.

## Install

You need an Android phone with Link to Windows.

### macOS

You need macOS 14 or later, on a Mac with Apple silicon or an Intel processor. Get
`PhoneLink-<version>.dmg` from [Releases](https://github.com/nnnlog/phone-link/releases/latest), open it
and drag Phone Link into Applications.

The app checks for updates once a day. To change that or get beta versions, go to Settings ›
General › Updates.

### Linux

For `x86_64` on Debian 12 or later, Ubuntu 24.04 or later and Fedora. On Arch you build the package.

**1. Install the package** for your distribution. It brings what the app needs, and the package
manager updates it.

<details>
<summary>Debian and Ubuntu</summary>

```bash
sudo apt install curl
sudo curl -fsSL https://nnnlog.github.io/phone-link/phonelink.gpg -o /usr/share/keyrings/phonelink.gpg
sudo curl -fsSL https://nnnlog.github.io/phone-link/phonelink.sources -o /etc/apt/sources.list.d/phonelink.sources
sudo apt update
sudo apt install phonelink
```

</details>

<details>
<summary>Fedora</summary>

```bash
sudo curl -fsSL https://nnnlog.github.io/phone-link/phonelink.repo -o /etc/yum.repos.d/phonelink.repo
sudo dnf install phonelink
```

</details>

<details>
<summary>Arch</summary>

```bash
sudo pacman -S --needed base-devel git
git clone https://github.com/nnnlog/phone-link.git
cd phone-link/gui/linux/packaging/arch
makepkg -si
```

</details>

**2. Open Phone Link** from your applications, or run `phonelink-linux`, and sign in as *First start*
below describes. From then on it opens in the system tray at login.

**3. Set up calls and the camera**, if you want them.

<details>
<summary>Calls</summary>

Calls use the Bluetooth hands-free profile, which PipeWire's WirePlumber takes by default. Give it to
Phone Link, then turn calls on in Settings › Calls:

```bash
mkdir -p ~/.config/wireplumber/wireplumber.conf.d
printf 'monitor.bluez.properties = {\n  bluez5.hfphsp-backend = "none"\n}\n' > ~/.config/wireplumber/wireplumber.conf.d/51-phonelink-no-hfp.conf
systemctl --user restart wireplumber pipewire pipewire-pulse
```

Bluetooth headsets then play media but no longer work as a microphone for other apps.

</details>

<details>
<summary>Phone as a camera</summary>

Install v4l2loopback (`v4l2loopback-dkms` on Debian, Ubuntu and Arch) and load it. Load it again
after a restart.

```bash
sudo modprobe v4l2loopback card_label="Phone Link" exclusive_caps=1
```

</details>

<details>
<summary>If it doesn't start, and removing it</summary>

- Phone Link keeps the sign-in in your desktop's keyring (GNOME Keyring, KWallet or KeePassXC). If it
  says it couldn't open its saved sign-in, the keyring isn't running or is locked.
- On GNOME the tray icon needs the AppIndicator extension. Without a tray, closing the window quits.
- To remove Phone Link, sign out in Settings, then `sudo apt remove phonelink`,
  `sudo dnf remove phonelink` or `sudo pacman -R phonelink-git`.

</details>

### First start

Open the app, sign in with your Microsoft account and pick your phone, or scan the QR code to pair a new
one.

Signing out deletes the messages, photos, contacts and notifications kept on your computer. For a bug
report, save the log from Settings › Advanced › Log. Personal details in the log are redacted.

## Build from source

### macOS

You need Xcode 26 or later, Rust with its two macOS targets, [`just`](https://github.com/casey/just) and
`python3`.

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
git clone https://github.com/nnnlog/phone-link.git
cd phone-link
just dmg
```

This builds `gui/mac/build/PhoneLink-<version>.dmg`, one app for Apple silicon and Intel Macs. Run `just`
to list the other recipes.

To sign with your own team, set it in `gui/mac/Signing.local.xcconfig` as
[`gui/mac/Signing.xcconfig`](gui/mac/Signing.xcconfig) describes. Without a team the app is signed ad-hoc, and
macOS asks for keychain access again after every build.

The camera requires a paid Apple Developer account and a provisioning profile with the System
Extension capability. Everything else works without it.

Builds for other Macs need a team with Developer ID certificates: `just distribute` signs one, and
`just distribute-notarized` also notarizes it.

### Linux

You need Rust 1.89 or later, `just`, a C++ compiler, CMake, the LLVM linker `lld`, and the development files
of Qt 6, PulseAudio and the SBC codec library. Without `lld` the build links with `gold`, which Rust warns is
deprecated, or with the system linker, which may fail. On Ubuntu:

```bash
sudo apt install build-essential cmake lld qt6-base-dev qt6-declarative-dev qt6-webengine-dev libpulse-dev libsbc-dev
```

In a clone of the repository, `just linux-run` builds and runs the app, and `just linux-deb` or
`just linux-rpm` builds a package. Run `just` to list the other recipes.

## Development

`just check` runs the engine's lints and tests and the macOS app's tests and translation check, all of
which run offline. On Linux, `just linux-check` runs the Linux app's lints, tests and log-call check.

| Directory | Contents |
|---|---|
| [`engine/`](engine/README.md) | The Rust core and the `phonelink` command-line tool |
| [`gui/mac/`](gui/mac/README.md) | The macOS app (SwiftUI) |
| [`gui/linux/`](gui/linux/README.md) | The Linux app (Rust and Qt/QML) |

## Disclaimer

This software is provided "as is", without warranty of any kind, and you use it at your own risk. The
authors are not liable for any damages arising from its use, including any action Microsoft takes on
your account or devices. See [LICENSE](LICENSE) for the full terms.

## License

Distributed under the MIT License. See [LICENSE](LICENSE) for more information.

Microsoft, Link to Windows and Windows are trademarks of the Microsoft group of companies.
All other trademarks are the property of their respective owners.
