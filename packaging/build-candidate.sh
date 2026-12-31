#!/usr/bin/env bash
# Run only in isolated disposable Fedora 45 CI; no install or release.
set -euo pipefail
export LC_ALL=C TZ=UTC
umask 022
base=17f18b4d3c3e698770ee6011fb4858a0091b66ae
git merge-base --is-ancestor "$base" HEAD
test "$(git status --porcelain --untracked-files=no)" = ""
version=0.2.0
test "$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml","rb"))["package"]["version"])')" = "$version"
revision=$(git rev-parse HEAD)
export SOURCE_DATE_EPOCH=$(git show -s --format=%ct HEAD)
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
out="$PWD/packaging-artifacts"
test ! -e "$out"
mkdir -p "$out" "$root/rpmbuild"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
name="nabzscope-$version"
git archive --prefix="$name/" "$revision" | tar -xf - -C "$root"
cd "$root/$name"
mkdir -p .cargo
export CARGO_HOME="$root/cargo"
# Only this step fetches registry inputs. Cargo.lock checksums pin crates.
cargo vendor --locked --versioned-dirs registry-vendor > .cargo/config.toml
# Guard the Fedora-compatible font policy in lockfile and source bundle.
if grep -q '^name = "epaint_default_fonts"$' Cargo.lock || find registry-vendor vendor -type f \( -iname 'Ubuntu-Light.ttf' -o -iname 'Hack-Regular.ttf' -o -iname 'UFL.txt' \) -print -quit | grep -q .; then
    echo "Forbidden default font bundle remains in build input" >&2
    exit 1
fi
# Inventory and preserve vendor notices: license review remains a release gate.
python3 - "$out/dependency-licenses.tsv" <<'PY'
import pathlib, tomllib, shutil, sys
registry=pathlib.Path("registry-vendor")
path_vendor=pathlib.Path("vendor")
dest=pathlib.Path("THIRD_PARTY_LICENSES")
dest.mkdir()
with open(sys.argv[1],"w",encoding="utf-8") as f:
    f.write("origin\tcrate\tversion\tdeclared_license\tlicense_files\n")
    crates=[("registry", p) for p in sorted(registry.iterdir())]
    if path_vendor.is_dir():
        crates += [("path", p) for p in sorted(path_vendor.iterdir())]
    for origin,p in crates:
        if not (p/"Cargo.toml").is_file(): continue
        meta=tomllib.loads((p/"Cargo.toml").read_text())["package"]
        files=[x for x in p.rglob("*") if x.is_file() and not x.is_symlink() and (x.name.upper().startswith(("LICENSE","LICENCE","UNLICENSE","COPYING","NOTICE","COPYRIGHT","OFL","UFL")) or str(x.relative_to(p))==meta.get("license-file",""))]
        for x in files:
            dst=dest/origin/p.name/x.relative_to(p)
            dst.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(x,dst)
        f.write("\t".join((origin,meta["name"],meta["version"],meta.get("license","REVIEW_REQUIRED"),str(len(files))))+"\n")
shutil.copyfile(sys.argv[1],dest/"dependency-licenses.tsv")
PY
# Archive bytes are normalized; binary reproducibility still requires identical toolchain.
tar --sort=name --mtime="@${SOURCE_DATE_EPOCH}" --owner=0 --group=0 --numeric-owner --format=gnu -C "$root" -cf - "$name" | gzip -n > "$root/rpmbuild/SOURCES/$name.tar.gz"
cp "$root/rpmbuild/SOURCES/$name.tar.gz" "$out/"
cp "packaging/nabzscope.spec" "$root/rpmbuild/SPECS/"
printf 'source=%s\nbase=%s\nsource_date_epoch=%s\n' "$revision" "$base" "$SOURCE_DATE_EPOCH" > "$out/build-inputs.txt"
rustc --version >> "$out/build-inputs.txt"
cargo --version >> "$out/build-inputs.txt"
rpm -qa --qf '%{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}\n' | sort > "$out/build-packages.txt"
# All build/check operations explicitly offline via Cargo frozen.
rpmspec -P --define "_topdir $root/rpmbuild" "$root/rpmbuild/SPECS/nabzscope.spec" > "$out/spec-expanded.txt"
rpmbuild -ba --define "_topdir $root/rpmbuild" "$root/rpmbuild/SPECS/nabzscope.spec"
find "$root/rpmbuild/RPMS" "$root/rpmbuild/SRPMS" -name '*.rpm' -exec cp -t "$out" {} +
cd "$out"
for r in *.rpm; do rpm -qp --qf '%{NAME} %{VERSION}-%{RELEASE}.%{ARCH}\n' "$r"; rpm -qpl "$r"; done > rpm-contents.txt
# Candidate has NOT passed linked SPDX/license review; not for distribution.
printf '%s\n' 'INTERNAL CANDIDATE ONLY: linked Rust crate and embedded font licensing review required before distribution.' > RELEASE-BLOCKED.txt
sha256sum -- *.rpm *.tar.gz dependency-licenses.tsv build-inputs.txt build-packages.txt spec-expanded.txt rpm-contents.txt RELEASE-BLOCKED.txt > SHA256SUMS
sha256sum -c SHA256SUMS
