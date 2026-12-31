# Source from the repository root. The caller creates a fresh directory with
# SFTP mkdir (no -p) so a repeated job cannot overwrite a previous one.
windows_job_paths() {
    case "$1" in
        ''|*[!A-Za-z0-9_-]*) echo 'Invalid Windows job name' >&2; return 2 ;;
    esac
    job_path="D:/Igarape/experiments/$1"
    job_sftp="/$job_path"
    job_cmd=$(printf '%s' "$job_path" | sed 's|/|\\|g')
}

prepare_windows_job() {
    windows_job_paths "$1" || return 1
    ready=$(tools/gpu/windows-store.sh check "$2") || return 1
    [ "$(printf '%s' "$ready" | tr -d '\r')" = READY ] || {
        echo 'Windows storage check failed' >&2
        return 1
    }
    echo "Windows: $job_path" >&2
}
