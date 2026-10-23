# MSI image for the self-hosted Linux runners: msitools 0.103 (wixl to build
# the MSI, msiextract and msiinfo to check it) and Python for the release
# tools. The runner image is Ubuntu 22.04, whose msitools is too old. The
# runners use the host's Docker daemon, which caches this image.
FROM ubuntu:24.04

RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      python3 wixl msitools \
 && rm -rf /var/lib/apt/lists/*
