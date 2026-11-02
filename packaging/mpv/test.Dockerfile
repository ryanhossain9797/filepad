FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        weston libegl1 libegl-mesa0 libgl1-mesa-dri xkb-data python3 patchelf dbus \
    && rm -rf /var/lib/apt/lists/* \
    && ! ldconfig -p | grep 'libmpv\.so'
ENV RENDERER=pixman LIBGL_ALWAYS_SOFTWARE=1
ARG TEST_UID=1000
ARG TEST_GID=1000
RUN if ! getent group "$TEST_GID" >/dev/null; then groupadd --gid "$TEST_GID" filepad-test; fi \
    && if ! getent passwd "$TEST_UID" >/dev/null; then useradd --uid "$TEST_UID" --gid "$TEST_GID" --create-home filepad-test; fi
