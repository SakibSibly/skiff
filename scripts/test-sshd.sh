#!/usr/bin/env bash
# Start a throwaway OpenSSH server for integration tests and print the env to export.
# Usage: eval "$(scripts/test-sshd.sh start)"   |   scripts/test-sshd.sh stop
set -euo pipefail
NAME=skiff-test-sshd
DIR=${SKIFF_TEST_DIR:-/tmp/skiff-test-sshd}
PORT=${SKIFF_TEST_PORT:-2222}
RT=${CONTAINER_RT:-$(command -v podman || command -v docker)}

case "${1:-start}" in
stop) "$RT" rm -f "$NAME" >/dev/null 2>&1 || true; rm -rf "$DIR" ;;
start)
  "$RT" rm -f "$NAME" >/dev/null 2>&1 || true
  rm -rf "$DIR"; mkdir -p "$DIR/pub"
  ssh-keygen -q -t ed25519 -N '' -f "$DIR/id_plain" -C plain
  ssh-keygen -q -t ed25519 -N 'correct horse' -f "$DIR/id_enc" -C enc
  ssh-keygen -q -t rsa -b 3072 -N '' -f "$DIR/id_rsa" -C rsa
  ssh-keygen -q -t ecdsa -b 256 -N '' -f "$DIR/id_ecdsa" -C ecdsa
  cat "$DIR"/id_*.pub > "$DIR/pub/keys.pub"
  chmod -R a+rX "$DIR/pub"
  "$RT" run -d --name "$NAME" -p "$PORT:2222" \
    -e PASSWORD_ACCESS=true -e USER_NAME=skiff -e USER_PASSWORD=skiff \
    -v "$DIR/pub:/pubkeys:ro,z" -e PUBLIC_KEY_DIR=/pubkeys \
    docker.io/linuxserver/openssh-server:latest >/dev/null
  for _ in $(seq 60); do
    (exec 3<>"/dev/tcp/127.0.0.1/$PORT") 2>/dev/null && sleep 2 && break; sleep 1
  done
  echo "export SKIFF_TEST_SSH_PORT=$PORT SKIFF_TEST_DIR=$DIR"
  ;;
esac
