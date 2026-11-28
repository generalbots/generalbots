# Kubernetes Deployment 🟡 BETA

Kubernetes deployment is not supported: this repository contains no manifests, Helm chart, operator or CI job that builds or applies one.

<img src="../../assets/guides/admin-map.svg" alt="The Admin guide path: install, secure, configure and operate the server.">

## When to use

- Never as a documented deployment option for this version. If Kubernetes is required, treat it as new work with its own design and CI.
- Use [Container Deployment (Incus)](./containers.md) for isolated components on one host, [Infrastructure Design](./infrastructure.md) for the reference single-host stack, or [Installation](../../desktop/getting-started/installation.md) for a desktop install.

## Before you start

| Check | Evidence |
|---|---|
| No chart | `find . -maxdepth 3 -name 'Chart.yaml' -o -name 'kustomization.yaml'` returns nothing. |
| No manifests | No `k8s/`, `deploy/` or `charts/` directory in the tree. |
| No automation | No CI job builds or applies a Kubernetes manifest. |
| Stateful boot | `botserver/src/main_module/init.rs` creates schemas, reads secrets, provisions the directory and materializes bots from Drive; none of that is split into schedulable workloads. |

## Steps

1. Record the requirement as a design decision in an issue; do not add a manifest to this book.
2. Provision the reference topology instead: Incus containers on one host with host-mounted data, as described in the container runbook.
3. If an external orchestrator is mandatory, own the chart and its lifecycle outside this repository, including its own health probes and upgrade path.

## Verify

| Check | Expected result |
|---|---|
| Repository scan | No chart or Kubernetes manifest is present. |
| Deployment | `incus list` shows the expected instances and the health check at `http://localhost:8080/health` returns 200. |
| Documentation | This page does not present Kubernetes as a supported target. |

## Roll back

Not applicable: this runbook changes nothing. To remove an external orchestrator you added yourself, delete its resources and return to the Incus procedure; never delete the host-mounted data directories.

## Limits

| Claim | Status |
|---|---|
| A Helm chart or `kustomization.yaml` | Absent. |
| Kubernetes-native scaling | Not implemented; do not claim it in a page about capacity. |
| Autoscaling policy built into the product | Not asserted; see the scaling runbook. |

## Related

- [Container Deployment (Incus)](./containers.md) — the supported container path.
- [Infrastructure Design](./infrastructure.md) — the single-host service layout.
- [Installation](../../desktop/getting-started/installation.md) — local and desktop setup.
