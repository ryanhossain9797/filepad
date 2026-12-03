ARG BASE
FROM ${BASE}
ARG SNAPSHOT
COPY debian-sources.lock /etc/filepad/debian-sources.lock
RUN printf '%s\n' \
        'Types: deb deb-src' "URIs: https://snapshot.debian.org/archive/debian/$SNAPSHOT" \
        'Suites: bookworm bookworm-updates' 'Components: main' \
        'Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg' '' \
        'Types: deb deb-src' "URIs: https://snapshot.debian.org/archive/debian-security/$SNAPSHOT" \
        'Suites: bookworm-security' 'Components: main' \
        'Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg' \
        >/etc/apt/sources.list.d/debian.sources \
    && echo 'Acquire::Check-Valid-Until "false";' >/etc/apt/apt.conf.d/50snapshot \
    && echo 'Acquire::Retries "5";' >>/etc/apt/apt.conf.d/50snapshot \
    && apt-get update \
    && apt-get upgrade -y --no-install-recommends \
    && apt-get install -y --no-install-recommends \
        ca-certificates curl nasm ninja-build pkg-config python3-venv python3-jinja2 \
        patchelf hwdata libvulkan-dev libass-dev libdav1d-dev libva-dev libegl1-mesa-dev libdrm-dev \
        libasound2-dev libpulse-dev libpipewire-0.3-dev zlib1g-dev libxkbcommon-x11-0 \
    && python3 -m venv --system-site-packages /opt/meson \
    && /opt/meson/bin/pip install --no-cache-dir meson==1.7.0
RUN cargo install --locked --root /usr/local cargo-auditable@0.7.7
ENV PATH="/opt/meson/bin:${PATH}"
