# Rebuild and install current source with: makepkg -fsi
# Keep makepkg's disposable src/pkg directories away from Rust's source tree.
BUILDDIR="$startdir/target/makepkg"
pkgname=omarkey
pkgver=0.1.0
pkgrel=1
pkgdesc='Native graphical editor for Omarchy keyboard remapping'
url='https://github.com/Bt-Shz/omarkey'
provides=('omarchy-keylayers')
conflicts=('omarchy-keylayers')
arch=('x86_64' 'aarch64')
license=('MIT' 'OFL-1.1')
depends=('keyd>=2.6.0' 'polkit' 'systemd' 'wayland' 'libxkbcommon' 'fontconfig' 'vulkan-icd-loader' 'libx11' 'libxcb')
makedepends=('cargo')
install=packaging/omarchy-keylayers.install
# Cargo's release profile already performs LTO and stripping.
options=('!lto' '!debug' '!strip')

build() {
  cd "$startdir"
  cargo build --release --locked
}

check() {
  cd "$startdir"
  cargo test --locked
}

package() {
  cd "$startdir"
  install -Dm755 target/release/omarkey "$pkgdir/usr/bin/omarkey"
  install -Dm755 target/release/omarkey-helper "$pkgdir/usr/lib/omarchy-keylayers/helper"
  install -Dm644 packaging/org.omarchy.keylayers.policy "$pkgdir/usr/share/polkit-1/actions/org.omarchy.keylayers.policy"
  install -Dm644 packaging/omarchy-keylayers-recover.service "$pkgdir/usr/lib/systemd/system/omarchy-keylayers-recover.service"
  install -Dm644 packaging/keyd-recovery.conf "$pkgdir/usr/lib/systemd/system/keyd.service.d/50-keylayers-recovery.conf"
  install -Dm644 packaging/omarchy-keylayers.desktop "$pkgdir/usr/share/applications/omarchy-keylayers.desktop"
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  install -Dm644 assets/fonts/Geist-OFL.txt "$pkgdir/usr/share/licenses/$pkgname/Geist-OFL.txt"
  install -Dm644 README.md "$pkgdir/usr/share/doc/$pkgname/README.md"
}
