#!/usr/bin/env bash
set -euo pipefail

if [[ -n "${MAA_TEST_DATA_HOME:-}" ]]; then
    echo "Using preinstalled MaaCore and resources"
    export XDG_DATA_HOME="$MAA_TEST_DATA_HOME"
else
    set -- "$@" --install-core
fi

exec cargo x test "$@"
