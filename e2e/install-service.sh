#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Run this on the computer from which virtax was installed. It writes the image name that e2e/image.sh printed into
# cluster.toml, and lets virtax's installer bring the image to the worker. All machines must be stopped, or the
# installer changes nothing.
#   install-service.sh DIRECTORY-OF-CLUSTER.TOML IMAGE
set -euo pipefail
cd "$1"
image=$2
python3 - "$image" <<'P'
import re, sys
s = open('cluster.toml').read()
entry = f'''[[cluster.guest_services]]
name = "amoeba"
image = "{sys.argv[1]}"
command = ["/newborn", "serve"]
hooks = ["after-start-from-point"]
'''
old = re.search(r'\[\[cluster\.guest_services\]\]\nname = "amoeba"\n(?:\w+ = .*\n)*', s)
at = old.span() if old else (s.index('[cluster.worker]'),) * 2
open('cluster.toml', 'w').write(s[:at[0]] + entry + ('' if old else '\n') + s[at[1]:])
P
./virtax-install up cluster.toml >up-service.log 2>&1 || {
	tail -5 up-service.log
	exit 1
}
echo "the guest service is $image"
