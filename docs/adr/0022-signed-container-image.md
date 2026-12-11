# ADR-0022: Publish a signed container image

- Status: Proposed
- Date: 2026-11-27

## Context

Some users operate Feljosit on a home server or a NAS and want a container image. The image must be
verifiable, minimal (ADR-0021) and labelled with the OCI labels.

## Options

1. Publish no image.
2. Compile the image again in the release workflow for each platform.
3. Put the static Linux executables of the release into a minimal image, and sign it.

## Decision

We use option 3:

- The release workflow puts the tested musl executables into `gcr.io/distroless/static-debian12:nonroot`. The
  image has no shell and runs as `nonroot` (UID 65532). The multi-platform build needs no emulation.
- Without a build argument, the `Dockerfile` compiles from the source code. CI builds and tests this image for
  each pull request.
- The image goes to `ghcr.io/nausicaea/feljosit`, with OCI labels, a SLSA provenance and an SBOM.
- Cosign signs the digest without a key (Sigstore keyless), and the workflow verifies the signature. The
  signature is in the public Rekor transparency log.
- The image sets `FELJOSIT_HOST=0.0.0.0`. The README tells users to publish the port only on `127.0.0.1`.
- Feljosit is process 1, so it handles `SIGTERM` and `SIGINT`: it waits a maximum of 5 seconds for the open
  requests and closes the database.

## Consequences

- Good: Users can verify the signature, the provenance and the SBOM. The image is approximately 3.5 MB.
- Bad: The connection from the host does not come from a loopback address. Thus the first user cannot be added
  in the browser (ADR-0019).
- Bad: The keyless signature needs the public Sigstore services.
