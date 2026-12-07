ARG TOOLCHAIN
FROM filepad-mpv:${TOOLCHAIN}
RUN apt-get update && apt-get install -y --no-install-recommends dbus gcc-mingw-w64-x86-64 && rm -rf /var/lib/apt/lists/*
RUN rustup component add clippy rustfmt && rustup target add x86_64-pc-windows-gnu
RUN cargo install uncomment --version 3.10.3 --locked --root /opt/filepad-tools
RUN cargo install cargo-deny --version 0.20.2 --locked --root /opt/filepad-tools
ENV PATH="/opt/filepad-tools/bin:${PATH}"
ARG TEST_UID=1000
ARG TEST_GID=1000
RUN if ! getent group "$TEST_GID" >/dev/null; then groupadd --gid "$TEST_GID" filepad-checks; fi \
    && if ! getent passwd "$TEST_UID" >/dev/null; then useradd --uid "$TEST_UID" --gid "$TEST_GID" --create-home filepad-checks; fi
