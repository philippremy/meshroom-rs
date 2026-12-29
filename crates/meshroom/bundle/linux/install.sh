#!/bin/sh
# Installs @NAME@ from its archive, for distributions without a package of it, and removes it
# again. It keeps a list of the files it installed, and deletes only files in that list, one by one.
set -eu
umask 022

name=@COMMAND@
product="@NAME@"
identifier=@ID@
# Loaded while Meshroom runs.
libraries="@LIBRARIES@"
phrase="DO AS I SAY"

usage() {
    cat <<EOF
Installs $product, or removes it.

  ./install.sh [--prefix FOLDER] [--yes]
  ./install.sh --uninstall [--prefix FOLDER] [--yes]

  --prefix FOLDER   Where to: programs go to FOLDER/bin, the rest to FOLDER/lib and
                    FOLDER/share. By default ~/.local, for you alone, or /usr/local for
                    everyone if root runs this.
  --uninstall       Remove what was installed there. Settings and projects are kept.
  --yes             Do not ask, but for places that belong to the package manager.

Once installed, FOLDER/lib/$name/uninstall.sh removes it as well.
EOF
}

# Each on a line of its own.
say() { printf '%s\n' "$@"; }
warn() { printf 'Warning: %s\n' "$*" >&2; }
fail() {
    printf 'Error: %s\n' "$*" >&2
    exit 1
}

# Asks for the phrase, whatever the options are.
insist() {
    printf 'To go on anyway, type "%s": ' "$phrase" >&2
    read -r answer || answer=
    [ "$answer" = "$phrase" ] || fail "nothing was changed"
}

# A folder's real path, through links, though its last parts may not exist yet.
resolve() {
    path=$1
    rest=
    while [ ! -d "$path" ]; do
        [ ! -e "$path" ] || fail "$path is not a folder"
        rest="/$(basename -- "$path")$rest"
        path=$(dirname -- "$path")
    done
    path=$(cd -P -- "$path" && pwd -P)
    printf '%s\n' "${path%/}$rest"
}

# Whether the package manager puts its files there.
managed() {
    case $1 in
        /usr/local | /usr/local/*) return 1 ;;
        /usr | /usr/* | /bin* | /sbin* | /lib* | /etc | /etc/* | /boot | /boot/* | /var | /var/lib* | \
            /dev | /dev/* | /proc* | /sys* | /run | /nix* | /gnu*) return 0 ;;
    esac
    return 1
}

# Whether a path of the list is one that this script installs: in one of three folders, and with
# Meshroom's name in it.
ours() {
    case /$1/ in
        */../* | */./* | *//*) return 1 ;;
    esac
    case $1 in
        "bin/$name" | "bin/${name}_batch" | "bin/${name}_compute" | "lib/$name/"?* | share/*"$identifier"* | share/man/*"/$name."*) return 0 ;;
    esac
    return 1
}

# Checks all of a list before anything in it is deleted.
check_list() {
    while read -r kind path; do
        case $kind in
            file) ours "$path" || fail "$list is damaged ($path): nothing was deleted" ;;
            folder)
                case /$path/ in
                    */../* | */./* | *//*) fail "$list is damaged ($path): nothing was deleted" ;;
                    /bin/* | /lib/* | /share/*) ;;
                    *) fail "$list is damaged ($path): nothing was deleted" ;;
                esac
                ;;
            *) fail "$list is damaged ($kind): nothing was deleted" ;;
        esac
    done <"$1"
}

# Deletes the files in a checked list, and the folders that were made for them, if they are empty.
delete_listed() {
    while read -r kind path; do
        if [ "$kind" = file ]; then
            rm -f -- "${prefix:?}/${path:?}"
        fi
    done <"$1"
    # The deepest first. `rmdir` leaves folders with anything in them.
    sed -n 's/^folder //p' "$1" | sort -r | while read -r path; do
        rmdir -- "${prefix:?}/${path:?}" 2>/dev/null || true
    done
}

# Makes a folder in the prefix and those it is in, and notes which are new.
make_folder() {
    if [ -d "${prefix:?}/$1" ]; then return; fi
    case $1 in */*) make_folder "${1%/*}" ;; esac
    mkdir -p -- "${prefix:?}/$1"
    printf 'folder %s\n' "$1" >>"$work/folders"
}

# Tells desktops about new or removed launchers, file types and icons, as packages do.
refresh() {
    share=${prefix:?}/share
    if command -v update-desktop-database >/dev/null && [ -d "$share/applications" ]; then
        update-desktop-database -q "$share/applications" 2>/dev/null || true
    fi
    if command -v update-mime-database >/dev/null && [ -d "$share/mime/packages" ]; then
        update-mime-database "$share/mime" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null && [ -f "$share/icons/hicolor/index.theme" ]; then
        gtk-update-icon-cache -q "$share/icons/hicolor" 2>/dev/null || true
    fi
}

# The file in which the user's shell reads its settings, and the line in it that adds the programs'
# folder to PATH.
shell_settings() {
    shell=$(basename -- "${SHELL:-sh}")
    line="export PATH=\"$prefix/bin:\$PATH\" # $product"
    case $shell in
        bash) settings=${HOME:?}/.bashrc ;;
        zsh) settings=${ZDOTDIR:-${HOME:?}}/.zshrc ;;
        fish)
            settings=${XDG_CONFIG_HOME:-${HOME:?}/.config}/fish/conf.d/$name.fish
            line="fish_add_path --global \"$prefix/bin\" # $product"
            ;;
        *) settings=${HOME:?}/.profile ;;
    esac
}

# Offers to add the programs' folder to PATH. A script cannot change that of the shell that started
# it, so a new shell is started in its place.
offer_path() {
    case :$PATH: in *:"$prefix/bin":*) return ;; esac
    shell_settings
    say "$prefix/bin is not on your PATH, so a terminal does not find the command $name."
    # Nobody to ask, or a path that would have to be quoted, differently for each shell.
    case $prefix in *[!A-Za-z0-9/._+@\ -]*) plain= ;; *) plain=1 ;; esac
    if [ -n "$yes" ] || [ ! -t 0 ] || [ ! -t 1 ] || [ -z "$plain" ]; then
        say "To add it, put this line into $settings:" "" "    $line" ""
        return
    fi
    say "  p  add it permanently, in $settings" \
        "  t  add it temporarily, in a new shell that lasts until you type exit" \
        "  n  leave it"
    printf 'Add it to PATH? [p/t/N] '
    read -r answer || answer=
    case $answer in
        [pP]*)
            if ! grep -qxF "$line" "$settings" 2>/dev/null; then
                mkdir -p -- "$(dirname -- "$settings")"
                # Its last line may have no end.
                if [ -s "$settings" ] && [ -n "$(tail -c 1 -- "$settings")" ]; then
                    printf '\n' >>"$settings"
                fi
                printf '%s\n' "$line" >>"$settings"
            fi
            say "Added to $settings. Terminals that are open already do not know it yet."
            ;;
        [tT]*) ;;
        *) return ;;
    esac
    new_shell=1
}

# Takes the line out again, unless there are other programs in the folder.
withdraw_path() {
    [ -n "${HOME:-}" ] || return 0
    shell_settings
    grep -qxF "$line" "$settings" 2>/dev/null || return 0
    if [ -d "$prefix/bin" ] && [ -n "$(ls -A -- "$prefix/bin")" ]; then
        say "$prefix/bin has other programs, so $settings still adds it to your PATH."
        return
    fi
    grep -vxF "$line" "$settings" >"$work/settings" || true
    # Into the file, which keeps its permissions and may be a link.
    cat "$work/settings" >"$settings"
    # A file of ours alone, for fish.
    if [ ! -s "$settings" ] && [ "$(basename -- "$settings")" = "$name.fish" ]; then
        rm -f -- "${settings:?}"
    fi
    say "$settings no longer adds $prefix/bin to your PATH."
}

clean_up() {
    for file in list new folders settings; do rm -f -- "${work:?}/$file"; done
    rmdir -- "${work:?}"
}

prefix=
uninstall=
yes=
new_shell=
here=$(cd -P -- "$(dirname -- "$0")" && pwd -P)
# The copy that is installed.
if [ "$(basename -- "$0")" = uninstall.sh ]; then
    uninstall=1
    prefix=$(cd -P -- "$here/../.." && pwd -P)
fi
while [ $# -gt 0 ]; do
    case $1 in
        --prefix)
            [ $# -gt 1 ] || fail "--prefix needs a folder"
            prefix=$2
            shift
            ;;
        --prefix=*) prefix=${1#--prefix=} ;;
        --uninstall) uninstall=1 ;;
        --yes | -y) yes=1 ;;
        --help | -h)
            usage
            exit
            ;;
        *) fail "unknown option $1, see --help" ;;
    esac
    shift
done

if [ -z "$prefix" ]; then
    if [ "$(id -u)" -eq 0 ]; then prefix=/usr/local; else prefix=${HOME:?}/.local; fi
    if [ -z "$yes" ]; then
        if [ -n "$uninstall" ]; then
            printf 'Where is %s installed? [%s] ' "$product" "$prefix"
        else
            printf 'Where to install %s? [%s] ' "$product" "$prefix"
        fi
        read -r answer || fail "no answer: use --yes or --prefix"
        # The shell does not do this in what it reads.
        # shellcheck disable=SC2088
        case $answer in
            "~") answer=${HOME:?} ;;
            "~/"*) answer=${HOME:?}/${answer#"~/"} ;;
        esac
        prefix=${answer:-$prefix}
    fi
fi
case $prefix in
    /*) ;;
    *) prefix=$PWD/$prefix ;;
esac
case $prefix/ in
    */../* | */./*) [ -d "$prefix" ] || fail "$prefix does not exist: give its path without . and .." ;;
esac
prefix=$(resolve "$prefix")
# Never the whole system, whatever is typed.
case $prefix in "" | /) fail "/ cannot be the folder to install to" ;; esac

list=$prefix/lib/$name/installed-files
work=$(mktemp -d)
trap clean_up EXIT
trap 'exit 1' HUP INT TERM
: >"$work/folders"
if [ -f "$list" ]; then
    # A copy, as the list is deleted with the rest.
    cp -- "$list" "$work/list"
    check_list "$work/list"
fi

if [ -n "$uninstall" ]; then
    [ -f "$work/list" ] || fail "$product was not installed in $prefix with this script"
    [ -w "$prefix/lib/$name" ] || fail "you may not write to $prefix: run this as root"
    if [ -z "$yes" ]; then
        printf 'Remove %s from %s? [y/N] ' "$product" "$prefix"
        read -r answer || answer=
        case $answer in [yY]*) ;; *) fail "nothing was changed" ;; esac
    fi
    delete_listed "$work/list"
    refresh
    withdraw_path
    say "$product was removed. Your settings and projects were kept."
    exit
fi

[ -x "$here/lib/$name/$name" ] || fail "run this in the folder that the archive has"
if managed "$prefix"; then
    warn "$prefix belongs to your distribution's package manager. Files that others put there can
break its packages and updates. Better are ~/.local, /usr/local or a folder in /opt."
    insist
fi

# The nearest folder that exists has to be writable.
parent=$prefix
while [ ! -d "$parent" ]; do parent=$(dirname -- "$parent"); done
[ -w "$parent" ] || fail "you may not write to $prefix: run this as root, or choose another folder"

(cd -- "$here" && find bin lib share ! -type d) | sort >"$work/new"
while read -r path; do
    ours "$path" || fail "the archive has a file that does not belong in it: $path"
done <"$work/new"

# Files of an earlier version are replaced, those of anyone else are not.
foreign=$(
    while read -r path; do
        if [ -e "$prefix/$path" ] || [ -L "$prefix/$path" ]; then
            if [ ! -f "$work/list" ] || ! grep -qxF "file $path" "$work/list"; then
                printf '  %s\n' "$prefix/$path"
            fi
        fi
    done <"$work/new"
)
if [ -n "$foreign" ]; then
    warn "these files are there already, and this script did not install them:"
    printf '%s\n' "$foreign" | head -n 10 >&2
    insist
fi

if [ -f "$work/list" ]; then
    say "Replacing the version in $prefix"
    delete_listed "$work/list"
else
    say "Installing $product to $prefix"
fi
# The list is there from the start, so that an installation that was stopped can be removed.
make_folder "lib/$name"
{
    sed 's/^/file /' "$work/new"
    printf 'file %s\n' "lib/$name/uninstall.sh" "lib/$name/installed-files"
    cat "$work/folders"
} >"$list"
: >"$work/folders"
while read -r path; do
    make_folder "${path%/*}"
    # Not through a link that is there.
    rm -f -- "${prefix:?}/${path:?}"
    cp -P -- "$here/$path" "$prefix/$path"
done <"$work/new"
cat "$work/folders" >>"$list"
cp -- "$here/install.sh" "$prefix/lib/$name/uninstall.sh"
chmod 755 "$prefix/lib/$name/uninstall.sh"

# With the whole path, as desktops may not look for programs in this folder.
escaped=$(printf '%s' "$prefix" | sed 's/[&|\\]/\\&/g')
sed -e "s|^Exec=$name|Exec=\"$escaped/bin/$name\"|" -e "s|^TryExec=.*|TryExec=$escaped/bin/$name|" \
    "$here/share/applications/$identifier.desktop" >"$prefix/share/applications/$identifier.desktop"
refresh

known=$(PATH=$PATH:/sbin:/usr/sbin ldconfig -p 2>/dev/null || true)
missing=
for library in $libraries; do
    case $known in
        "" | *"$library "*) ;;
        *) missing="$missing $library" ;;
    esac
done
[ -z "$missing" ] || warn "libraries that a window needs were not found:$missing"
if ! problem=$("$prefix/bin/$name" --help 2>&1 >/dev/null); then
    warn "$product does not start on this system:"
    printf '%s\n' "$problem" | head -n 5 >&2
fi
say "Done. To remove it, run $prefix/lib/$name/uninstall.sh"
offer_path
if [ -n "$new_shell" ]; then
    say "Starting a new shell, in which $name works."
    trap - EXIT
    clean_up
    PATH=$prefix/bin:$PATH
    export PATH
    exec "${SHELL:-/bin/sh}"
fi
