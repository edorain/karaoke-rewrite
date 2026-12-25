#!/usr/bin/env bash
# Interactive installer for the existing Linux Docker Compose deployment.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")"

fail() { printf '%s\n' "$*" >&2; exit 1; }
ask() {
    local prompt=$1 default=$2
    printf '%s [%s]: ' "$prompt" "$default" >&2
    IFS= read -r answer || fail 'Setup cancelled.'
    answer=${answer:-$default}
}
confirm() {
    ask "$1" "$2"
    [[ $answer == [yY] || $answer == [yY][eE][sS] ]]
}

usage='Usage: ./install.sh [--local-build] [--reconfigure]'
local_build=false
# Saved answers are reused unless --reconfigure asks every question again.
reuse=true
for argument in "$@"; do
    case $argument in
        --local-build) [[ $local_build == false ]] || fail "$usage"; local_build=true ;;
        --reconfigure) [[ $reuse == true ]] || fail "$usage"; reuse=false ;;
        *) fail "$usage" ;;
    esac
done
release_tag=
if [[ $local_build == false ]] && command -v git >/dev/null && ! git symbolic-ref -q HEAD >/dev/null 2>&1 &&
    tags=$(git tag --points-at HEAD 2>/dev/null); then
    while IFS= read -r tag; do
        if [[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
            [[ -z $release_tag ]] || fail 'Multiple release tags identify this checkout. Use --local-build or check out a unique release.'
            release_tag=$tag
        fi
    done <<< "$tags"
fi

[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || fail 'Requires x86-64 Linux.'
uid=$(id -u)
gid=$(id -g)
[[ $uid != 0 ]] || fail 'Run ./install.sh as the desktop user, without sudo.'
[[ -n ${XDG_RUNTIME_DIR:-} && -n ${WAYLAND_DISPLAY:-} ]] || fail 'Open a terminal in your Wayland desktop session.'
wayland_display=${WAYLAND_DISPLAY#"$XDG_RUNTIME_DIR/"}
[[ -S $XDG_RUNTIME_DIR/$wayland_display ]] || fail 'Wayland socket is missing. Check your desktop session.'
[[ -S $XDG_RUNTIME_DIR/pulse/native ]] || fail 'PulseAudio-compatible socket is missing. Start your desktop audio service.'
command -v flock >/dev/null || fail 'Missing flock (util-linux). See docs/DOCKER.md.'
exec 9>.env.install.lock
flock -n 9 || fail 'Another installer is already running.'

# Use the host's package manager only after the operator agrees.
if ! command -v docker >/dev/null || ! docker compose version >/dev/null 2>&1 ||
    { [[ -z $release_tag ]] && ! docker buildx version >/dev/null 2>&1; }; then
    printf 'Docker Engine, Compose and Buildx are required. See docs/DOCKER.md.\n'
    if command -v pacman >/dev/null && confirm 'Install the prerequisites with pacman?' n; then
        sudo pacman -Syu --needed git curl docker docker-buildx docker-compose
        sudo systemctl enable --now docker
    else
        fail 'Install Docker prerequisites and run ./install.sh again.'
    fi
fi
for command in ip curl realpath sha256sum; do
    command -v "$command" >/dev/null || fail "Missing $command. See docs/DOCKER.md."
done

docker_cmd=(docker)
# Choose only the local rootful engine used by this deployment.
if ! security=$(docker info --format '{{json .SecurityOptions}}' 2>/dev/null); then
    printf 'Docker needs administrator access. Using sudo for Docker commands.\n'
    docker_cmd=(sudo docker)
    security=$("${docker_cmd[@]}" info --format '{{json .SecurityOptions}}') || fail 'Cannot access Docker. Start the Docker service and retry.'
fi
[[ $security != *rootless* ]] || fail 'This deployment requires rootful Docker Engine. See docs/DOCKER.md.'
endpoint=${DOCKER_HOST:-$("${docker_cmd[@]}" context inspect --format '{{.Endpoints.docker.Host}}')}
[[ $endpoint == unix://* ]] || fail 'Select a local Docker Engine before installing.'
"${docker_cmd[@]}" compose version >/dev/null
if [[ -z $release_tag ]]; then "${docker_cmd[@]}" buildx version >/dev/null; fi

# Let Compose parse dotenv syntax; never source an operator's .env as shell code.
managed=(COMPOSE_FILE COMPOSE_PATH_SEPARATOR KARAOKE_LIBRARY_ROOT KARAOKE_LAN_IP KARAOKE_UID KARAOKE_GID
    KARAOKE_RUNTIME_DIR KARAOKE_WAYLAND_DISPLAY KARAOKE_MPV_SCREEN KARAOKE_SEPARATOR_CACHE_DIR
    KARAOKE_ROFORMER_MODEL_DIR KARAOKE_GUEST_PORT KARAOKE_HOST_PORT KARAOKE_RELEASE_IMAGE)
unset "${managed[@]}" COMPOSE_ENV_FILES COMPOSE_DISABLE_ENV_FILE
# CLI flags and the generated file define the deployment regardless of caller overrides.
declare -A current=() selected=()
if [[ -f .env ]]; then
    environment=$(printf 'services: {}\n' | "${docker_cmd[@]}" compose --env-file .env -f - config --environment) || fail 'Cannot read .env. Correct it and retry.'
    while IFS= read -r line; do
        key=${line%%=*}
        for name in "${managed[@]}"; do
            if [[ $key == "$name" && $line == *=* ]]; then
                current[$name]=${line#*=}
            fi
        done
    done <<< "$environment"
fi

# Reuse a saved setting instead of asking, and say which value is kept.
kept=false
keep() {
    local name=$1 label=$2
    [[ $reuse == true && -n ${current[$name]:-} ]] || return 1
    answer=${current[$name]}
    printf 'Keeping %s: %s\n' "$label" "$answer"
    kept=true
}

# Compose can accept named ports, but the karaoke server requires numeric ports.
guest_port=${current[KARAOKE_GUEST_PORT]:-8787}
host_port=${current[KARAOKE_HOST_PORT]:-8788}
for name in guest_port host_port; do
    value=${!name}
    [[ $value =~ ^[0-9]{1,5}$ ]] && ((10#$value >= 1 && 10#$value <= 65535)) ||
        fail "Invalid Compose configuration: KARAOKE_${name^^} must be a port from 1 to 65535."
done
((10#$host_port != 18787)) || fail 'Invalid Compose configuration: port 18787 is reserved for the internal relay.'

absolute_path() {
    local value=$1
    case $value in
        '~') value=$HOME ;;
        '~/'*) value=$HOME/${value:2} ;;
    esac
    [[ $value != *$'\n'* && $value != *$'\r'* ]] || fail 'Directory paths must fit on one line.'
    realpath -m -- "$value"
}

keep KARAOKE_LIBRARY_ROOT 'song directory' ||
    ask 'Song directory' "${current[KARAOKE_LIBRARY_ROOT]:-$HOME/Music/Karaoke}"
library=$(absolute_path "$answer")
selected[KARAOKE_LIBRARY_ROOT]=$library

# ip's global addresses exclude loopback and include all candidate LAN interfaces.
addresses=$(ip -o -4 addr show scope global)
mapfile -t ips < <(awk '{split($4, address, "/"); print address[1]}' <<< "$addresses" | sed '/^$/d')
((${#ips[@]})) || fail 'No LAN IPv4 address found. Connect to your home network.'
route=$(ip -4 route show default)
interface=$(awk 'NR == 1 {for(i=1;i<NF;i++) if($i=="dev") {print $(i+1); exit}}' <<< "$route")
default_ip=$(awk -v interface="$interface" '$2==interface {split($4, address, "/"); print address[1]; exit}' <<< "$addresses")
default_ip=${default_ip:-${ips[0]}}
saved_ip=${current[KARAOKE_LAN_IP]:-}
if [[ -n $saved_ip && " ${ips[*]} " == *" $saved_ip "* ]]; then
    default_ip=$saved_ip
    keep KARAOKE_LAN_IP 'LAN address' && selected[KARAOKE_LAN_IP]=$answer
elif [[ $reuse == true && -n $saved_ip ]]; then
    printf 'Saved LAN address %s is not available on this machine now.\n' "$saved_ip"
fi
if [[ -z ${selected[KARAOKE_LAN_IP]:-} ]]; then
    printf 'LAN addresses: %s\n' "${ips[*]}"
    while true; do
        ask 'LAN address' "$default_ip"
        if printf '%s\n' "${ips[@]}" | grep -Fxq -- "$answer"; then
            selected[KARAOKE_LAN_IP]=$answer
            break
        fi
        printf 'Choose one of the listed IPv4 addresses.\n' >&2
    done
fi
selected[KARAOKE_UID]=$uid
selected[KARAOKE_GID]=$gid
selected[KARAOKE_RUNTIME_DIR]=$XDG_RUNTIME_DIR
selected[KARAOKE_WAYLAND_DISPLAY]=$wayland_display
# An earlier run leaves KARAOKE_MPV_SCREEN out when automatic output was chosen.
if keep KARAOKE_MPV_SCREEN 'TV output'; then
    :
elif [[ $reuse == true && -n ${current[COMPOSE_FILE]:-} && ! ${current[KARAOKE_MPV_SCREEN]+set} ]]; then
    answer=
    printf 'Keeping TV output: automatic\n'
    kept=true
else
    if command -v wlr-randr >/dev/null; then
        wlr-randr | awk '/^[^[:space:]]/{print}' || printf 'Could not list TV outputs.\n' >&2
    elif command -v kscreen-doctor >/dev/null; then
        kscreen-doctor -o || printf 'Could not list TV outputs.\n' >&2
    fi
    ask 'TV output (blank for automatic)' "${current[KARAOKE_MPV_SCREEN]:-}"
fi
if [[ -n $answer ]]; then
    selected[KARAOKE_MPV_SCREEN]=$answer
elif [[ ${current[KARAOKE_MPV_SCREEN]+set} ]]; then
    fail 'Remove the empty KARAOKE_MPV_SCREEN entry from .env to use automatic TV output.'
fi

model_checkpoint=mel_band_roformer_instrumental_becruily.ckpt
model_config=config_mel_band_roformer_instrumental_becruily.yaml
checkpoint_hash=a8da6632a1c25efb1c9be783ce9ea367d226d4b918cd6c3717c8b1d7a396041d
config_hash=a222235643d329817a1123d82d8eb38392d919e90ed597e053de49c092d3b442
verify_models() {
    [[ -r $1/$model_checkpoint && -r $1/$model_config ]] || return 1
    (cd -- "$1" && printf '%s  %s\n' \
        "$checkpoint_hash" "$model_checkpoint" "$config_hash" "$model_config" | sha256sum --check)
}

# Fetch missing files from their upstream publishers, with the same pinned hashes
# checked by the runtime helper. A failed download never replaces a model file.
download_model() (
    cd -- "$1" || exit 1
    local name=$2 hash=$3 url=$4 temporary
    if [[ -e $name ]]; then exit 0; fi
    temporary=$(mktemp .model.XXXXXX) || exit 1
    trap 'rm -f -- "$temporary"' EXIT
    curl --fail --location --connect-timeout 10 --retry 2 --proto '=https' --output "$temporary" "$url" || exit 1
    printf '%s  %s\n' "$hash" "$temporary" | sha256sum --check || exit 1
    mv -n -- "$temporary" "$name"
)

obtain_models() {
    local directory=$1 release=https://github.com/nomadkaraoke/python-audio-separator/releases/download/model-configs
    local source=https://huggingface.co/becruily/mel-band-roformer-instrumental/resolve/1bbef42
    mkdir -p -- "$directory" || return 1
    if ! download_model "$directory" "$model_checkpoint" "$checkpoint_hash" "$source/$model_checkpoint"; then
        download_model "$directory" "$model_checkpoint" "$checkpoint_hash" "$release/$model_checkpoint" || return 1
    fi
    download_model "$directory" "$model_config" "$config_hash" "$release/$model_config"
}

# Selection is retained in .env so plain Compose commands use the same files.
base=compose.yaml
roformer=compose.yaml:compose.instrumentals.roformer.yaml
cuda=compose.yaml:compose.instrumentals.yaml
cpu=compose.yaml:compose.instrumentals.yaml:compose.instrumentals.cpu.yaml
preset=4
if command -v nvidia-smi >/dev/null && nvidia-smi -L >/dev/null 2>&1; then
    preset=1
fi
preset_names=('' 'Mel-Band Roformer (NVIDIA CUDA)' 'HTDemucs (NVIDIA CUDA)' 'HTDemucs (CPU)' 'Basic playback')
current_preset=${current[COMPOSE_FILE]:-}
saved_preset=
case ${current_preset%:compose.release.yaml} in
    "$roformer") preset=1; saved_preset=1 ;;
    "$cuda") preset=2; saved_preset=2 ;;
    "$cpu") preset=3; saved_preset=3 ;;
    "$base") preset=4; saved_preset=4 ;;
    '') if [[ -n ${current[KARAOKE_ROFORMER_MODEL_DIR]:-} && $preset == 1 ]]; then preset=1; fi ;;
    *) printf 'Existing custom COMPOSE_FILE: %s\n' "${current[COMPOSE_FILE]}"
       confirm 'Replace it with a standard karaoke preset?' n || fail 'Custom Compose configuration preserved.' ;;
esac
[[ $reuse == true ]] || saved_preset=
first_pass=true
while true; do
    # A saved preset that fails its checks below is asked about on the next pass.
    if [[ $first_pass == true && -n $saved_preset ]]; then
        preset=$saved_preset
        printf 'Keeping vocal separation: %s\n' "${preset_names[preset]}"
        kept=true
    else
        [[ $first_pass == true ]] || reuse=false
        printf '\n1. Mel-Band Roformer (recommended, NVIDIA CUDA)\n2. HTDemucs (NVIDIA CUDA)\n3. HTDemucs (CPU)\n4. Basic playback\n'
        ask 'Vocal separation' "$preset"
        preset=$answer
    fi
    first_pass=false
    case $preset in
        1|2)
            if ! command -v nvidia-smi >/dev/null || ! nvidia-smi -L >/dev/null 2>&1; then
                printf 'NVIDIA driver unavailable. See the NVIDIA setup in docs/DOCKER.md, or choose another preset.\n' >&2
                preset=4
                continue
            fi
            if ! "${docker_cmd[@]}" run --rm --gpus all ubuntu:24.04 nvidia-smi; then
                printf 'CUDA container access failed. Configure the NVIDIA Container Toolkit using docs/DOCKER.md and retry, or select another preset.\n' >&2
                preset=1
                continue
            fi ;;
        3|4) ;;
        *) printf 'Choose 1, 2, 3 or 4.\n' >&2; preset=4; continue ;;
    esac
    if [[ $preset == 1 ]]; then
        default_models=${current[KARAOKE_ROFORMER_MODEL_DIR]:-$HOME/.local/share/karaoke/roformer-models}
        if [[ -z ${current[KARAOKE_ROFORMER_MODEL_DIR]:-} && -f target/separation-quality-study/models/$model_checkpoint ]]; then
            default_models=$PWD/target/separation-quality-study/models
        fi
        if ! keep KARAOKE_ROFORMER_MODEL_DIR 'Roformer model directory'; then
            printf 'Roformer requires an approximately 871 MB checkpoint and matching YAML.\n'
            ask 'Roformer model directory' "$default_models"
        fi
        models=$(absolute_path "$answer")
        [[ $models/ != "$library/"* ]] || fail 'Place the model directory outside the song library.'
        if [[ ! -e $models/$model_checkpoint || ! -e $models/$model_config ]]; then
            if confirm 'Download missing model files directly from their publishers?' y; then
                if ! obtain_models "$models"; then
                    printf 'Model download failed. Retry or choose another preset.\n' >&2
                    continue
                fi
            fi
        fi
        if ! verify_models "$models"; then
            printf 'Model files missing or checksum mismatch. Obtain the two verified files described in docs/DOCKER.md, then select Roformer again or choose an alternative.\n' >&2
            continue
        fi
        selected[KARAOKE_ROFORMER_MODEL_DIR]=$models
    fi
    if [[ $preset != 4 ]]; then
        keep KARAOKE_SEPARATOR_CACHE_DIR 'instrumental cache directory' ||
            ask 'Instrumental cache directory' "${current[KARAOKE_SEPARATOR_CACHE_DIR]:-$HOME/.cache/karaoke/instrumentals}"
        cache=$(absolute_path "$answer")
        [[ $cache/ != "$library/"* && $library/ != "$cache/"* ]] || fail 'Place the cache outside the song library.'
        if [[ $preset == 1 ]]; then
            [[ $cache/ != "$models/"* && $models/ != "$cache/"* ]] || fail 'Keep model assets and instrumental cache in separate directories.'
        fi
        selected[KARAOKE_SEPARATOR_CACHE_DIR]=$cache
    fi
    case $preset in
        1) selected[COMPOSE_FILE]=$roformer; variant=roformer ;;
        2) selected[COMPOSE_FILE]=$cuda; variant=demucs-cuda ;;
        3) selected[COMPOSE_FILE]=$cpu; variant=demucs-cpu ;;
        4) selected[COMPOSE_FILE]=$base; variant=basic ;;
    esac
    if [[ -n $release_tag ]]; then
        selected[COMPOSE_FILE]+=":compose.release.yaml"
        release_registry=ghcr.io/edorain/karustoke
        if [[ $release_tag == v0.1.0 ]]; then
            release_registry=ghcr.io/edorain/karaoke-rewrite
        fi
        selected[KARAOKE_RELEASE_IMAGE]="$release_registry:$release_tag-$variant"
        printf 'Release image: %s\n' "${selected[KARAOKE_RELEASE_IMAGE]}"
    elif [[ ${current[KARAOKE_RELEASE_IMAGE]+set} ]]; then
        selected[KARAOKE_RELEASE_IMAGE]=''
    fi
    selected[COMPOSE_PATH_SEPARATOR]=:
    break
done
if [[ $kept == true ]]; then
    printf 'To change kept settings, run ./install.sh --reconfigure\n'
fi

# Preserve the original dotenv text and append only changed managed assignments.
# Escape backslashes, quotes and interpolation within Compose double quotes.
write_setting() {
    local value=$2
    [[ $value != *$'\n'* && $value != *$'\r'* ]] || fail "Invalid multiline value for $1."
    value=${value//\\/\\\\}
    value=${value//\"/\\\"}
    value=${value//\$/\$\$}
    printf '%s="%s"\n' "$1" "$value"
}

umask 077
candidate=$(mktemp .env.install.XXXXXX)
trap 'rm -f -- "$candidate"' EXIT
if [[ -f .env ]]; then cat .env > "$candidate"; fi
changed=false
for name in "${managed[@]}"; do
    if [[ ${selected[$name]+set} && ( ! ${current[$name]+set} || ${selected[$name]} != "${current[$name]}" ) ]]; then
        if [[ $changed == false && -s $candidate ]]; then printf '\n' >> "$candidate"; fi
        write_setting "$name" "${selected[$name]}" >> "$candidate"
        changed=true
    fi
done
"${docker_cmd[@]}" compose --env-file "$candidate" config --quiet || fail 'Invalid Compose configuration. Existing .env was preserved.'
# Inspect the project using the validated candidate, including installations
# started manually without a COMPOSE_FILE setting.
running=$("${docker_cmd[@]}" compose --env-file "$candidate" ps --status running --services) || fail 'Cannot inspect the existing stack.'
if [[ -n $running ]]; then
    printf 'A karaoke stack is running. Restarting it resets the live queue.\n'
    confirm 'Save settings and restart karaoke?' n || exit 0
else
    confirm 'Save settings and start karaoke?' y || exit 0
fi
mkdir -p -- "$library"
[[ -w $library ]] || fail "Song directory is not writable: $library"
if [[ $preset != 4 ]]; then
    mkdir -p -- "$cache"
    [[ -w $cache ]] || fail "Cache directory is not writable: $cache"
fi
if [[ $changed == true || ! -f .env ]]; then mv -- "$candidate" .env; fi

if [[ -n $release_tag ]]; then
    "${docker_cmd[@]}" compose pull --policy missing karaoke ||
        fail 'Image pull failed. Settings saved; rerun ./install.sh to retry, or use ./install.sh --local-build.'
else
    "${docker_cmd[@]}" compose build karaoke || fail 'Build failed. Settings saved; rerun ./install.sh to retry.'
fi
if [[ $preset != 4 ]]; then
    separator=karaoke-demucs
    if [[ $preset == 1 ]]; then separator=karaoke-roformer; fi
    "${docker_cmd[@]}" compose run --rm --no-deps --entrypoint "/usr/local/bin/$separator" karaoke --check ||
        fail 'Instrumental readiness check failed. Rerun ./install.sh to retry or select another preset.'
fi
"${docker_cmd[@]}" compose up -d --no-build || fail 'Startup failed. Inspect docker compose logs karaoke, then retry.'
guest_origin=http://${selected[KARAOKE_LAN_IP]}:$guest_port
host_origin=http://127.0.0.1:$host_port
# The server can take a moment to initialize, especially with instrumental assets.
ready=false
for ((attempt=0; attempt<30; attempt++)); do
    if sh deploy/docker/check.sh "$guest_origin" "$host_origin" >/dev/null 2>&1; then ready=true; break; fi
    sleep 1
done
[[ $ready == true ]] || fail 'Karaoke started but the deployment check failed. Run docker compose logs karaoke to diagnose.'
"${docker_cmd[@]}" compose logs --no-log-prefix karaoke
printf '\nKaraoke is ready. Scan the TV QR or use the private Guest join URL above.\n'
printf 'Local controls: %s/\nTV display: %s/tv\n' "$host_origin" "$host_origin"
printf 'Start: %s compose up -d\nStop: %s compose down\n' "${docker_cmd[*]}" "${docker_cmd[*]}"
