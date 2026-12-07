#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors
#
# Seeds the fuzz target with the repository's own fixtures.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p corpus/read
cp ../fixtures/powertab-editor/*.ptb corpus/read/
