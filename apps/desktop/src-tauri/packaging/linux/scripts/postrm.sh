#!/bin/sh
set -e

NAME=meshnode
DATA=/var/lib/meshnode
INSTALL_FLAG=/run/meshnode-package-install

case "$1" in
  abort-install | abort-upgrade) rm -f "$INSTALL_FLAG" ;;
esac

if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
  systemctl daemon-reload || true
fi

if [ "$1" != purge ]; then
  exit 0
fi

rm -rf "$DATA"
if getent passwd "$NAME" >/dev/null; then
  if command -v userdel >/dev/null 2>&1; then
    userdel "$NAME" || true
  elif command -v deluser >/dev/null 2>&1; then
    deluser --system "$NAME" || true
  fi
fi
if getent group "$NAME" >/dev/null; then
  if command -v groupdel >/dev/null 2>&1; then
    groupdel "$NAME" || true
  elif command -v delgroup >/dev/null 2>&1; then
    delgroup --system "$NAME" || true
  fi
fi

exit 0
