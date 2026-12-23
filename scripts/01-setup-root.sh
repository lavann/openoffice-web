#!/usr/bin/env bash
# Run as root inside WSL Ubuntu 24.04. Package list mirrors apache/openoffice .devcontainer/Dockerfile.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

apt-get update
apt-get install -y --no-install-recommends \
    ant autoconf automake bison build-essential ccache curl default-jdk fakeroot flex gawk gperf \
    junit4 libarchive-zip-perl libcups2-dev libfontconfig1-dev libfreetype-dev \
    libgdk-pixbuf-xlib-2.0-dev libgtk2.0-dev libpam0g-dev libx11-dev libxaw7-dev libxext-dev \
    libxml-parser-perl libxrandr-dev libxt-dev patch perl pkg-config python3 python3-pip \
    python3-venv rpm unzip zip zlib1g-dev \
    git ca-certificates xz-utils

# Not in upstream's list, but the Java modules run JUnit through Ant during the build.
apt-get install -y --no-install-recommends ant-optional libhamcrest-java

id aoo >/dev/null 2>&1 || useradd -m -s /bin/bash aoo
echo "setup complete: $(lsb_release -ds), gcc $(gcc -dumpfullversion), $(nproc) cores"
