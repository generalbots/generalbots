
"use strict";

    var AUTO_DEV_VM_RUNTIMES = {};
    var AUTO_DEV_VM_RELEASED = {};
    var AUTO_DEV_VM_IN_FLIGHT = {};
    var PROJECT_SELECTION_EPOCH = 0;

    function devVmText(key, fallback, params) {
        var value;
        if (typeof vibeShellT === "function") {
            value = vibeShellT(key, fallback, params);
        } else {
            value = window.gbT ? window.gbT(key, fallback, params) : fallback;
            if (value == null) value = fallback == null ? key : fallback;
        }
        if (!params) return String(value);
        return Object.keys(params).reduce(function (out, name) {
            var pattern = new RegExp("\\{\\s*\\$?\\s*" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
            return out.replace(pattern, String(params[name] == null ? "" : params[name]));
        }, String(value));
    }

    function devVmProjectIdOf(project) {
        var id = project && (project.project_id != null ? project.project_id : project.id);
        return id == null ? "" : String(id);
    }

    function devVmShell() {
        if (window.VibeShell) return window.VibeShell;
        return typeof S !== "undefined" ? S : null;
    }

    function devVmWorkspaceName(projectId) {
        var pid = String(projectId || "");
        if (typeof knownProjects !== "undefined" && Array.isArray(knownProjects)) {
            var match = knownProjects.find(function (project) {
                return devVmProjectIdOf(project) === pid;
            });
            if (match && match.name) return String(match.name);
        }
        var shell = devVmShell();
        if (shell && typeof shell.projectId === "function" && String(shell.projectId() || "") === pid &&
            typeof shell.projectName === "function") {
            var currentName = shell.projectName();
            if (currentName && String(currentName) !== "vibe") return String(currentName);
        }
        return pid;
    }

    function noteDevVmStarted(projectId, started) {
        var pid = String(projectId || "");
        if (!pid) return;
        var previous = AUTO_DEV_VM_RUNTIMES[pid];
        var vmId = "";
        if (started && started.vm_id != null) vmId = String(started.vm_id);
        else if (started && started.vm && started.vm.id != null) vmId = String(started.vm.id);
        else if (started && started.id != null) vmId = String(started.id);
        AUTO_DEV_VM_RUNTIMES[pid] = {
            projectId: pid,
            container: started && started.container != null ? String(started.container) : "",
            vmId: vmId,
            generation: (previous ? previous.generation : 0) + 1,
            state: "running"
        };
        delete AUTO_DEV_VM_RELEASED[pid];
        delete AUTO_DEV_VM_IN_FLIGHT[pid];
    }

    function devVmCaptureCleanup(projectId, mode, expectedProjectId) {
        var pid = String(projectId || "");
        if (!pid) return null;
        var runtime = AUTO_DEV_VM_RUNTIMES[pid];
        return {
            projectId: pid,
            workspaceName: devVmWorkspaceName(pid),
            mode: mode || "release",
            expectedProjectId: expectedProjectId == null ? "" : String(expectedProjectId),
            epoch: PROJECT_SELECTION_EPOCH,
            runtimeGeneration: runtime ? runtime.generation : 0,
            runtimeVmId: runtime && runtime.vmId ? runtime.vmId : "",
            runtimeContainer: runtime && runtime.container ? runtime.container : "",
            lastKnownState: runtime && runtime.state ? String(runtime.state) : ""
        };
    }

    function beginDevVmSwitchCleanup(previousProjectId, nextProjectId) {
        var snapshot = devVmCaptureCleanup(previousProjectId, "switch", nextProjectId);
        PROJECT_SELECTION_EPOCH += 1;
        if (snapshot) snapshot.epoch = PROJECT_SELECTION_EPOCH;
        return snapshot;
    }

    function releaseOutgoingDevVm(snapshot) {
        if (!snapshot) return Promise.resolve({ ok: true, stopped: false, reason: "no-project" });
        return releaseDevVmSnapshot(snapshot);
    }

    function stopDevVm(projectId) {
        var pid = String(projectId || "");
        if (!pid) return Promise.resolve({ ok: true, stopped: false, reason: "no-project" });
        var shell = devVmShell();
        var current = shell && typeof shell.projectId === "function" ? String(shell.projectId() || "") : "";
        return releaseDevVmSnapshot(devVmCaptureCleanup(pid, "close", current || pid));
    }

    function devVmSelectionCurrent(snapshot) {
        var pid = snapshot.projectId;
        if (PROJECT_SELECTION_EPOCH !== snapshot.epoch) return false;
        var shell = devVmShell();
        var current = shell && typeof shell.projectId === "function" ? String(shell.projectId() || "") : "";
        if (snapshot.mode === "switch") {
            if (current !== snapshot.expectedProjectId) return false;
            if (current === pid) return false;
            return true;
        }
        if (snapshot.expectedProjectId && current && current !== snapshot.expectedProjectId) return false;
        return true;
    }

    function devVmRuntimeStillCurrent(snapshot) {
        var runtime = AUTO_DEV_VM_RUNTIMES[snapshot.projectId];
        var generation = runtime ? runtime.generation : 0;
        if (generation !== snapshot.runtimeGeneration) return false;
        if (snapshot.runtimeVmId && runtime && runtime.vmId && runtime.vmId !== snapshot.runtimeVmId) return false;
        if (snapshot.runtimeContainer && runtime && runtime.container && runtime.container !== snapshot.runtimeContainer) return false;
        return true;
    }

    function devVmSnapshotGateOpen(snapshot) {
        return devVmSelectionCurrent(snapshot) && devVmRuntimeStillCurrent(snapshot);
    }

    function selectDevelopmentVmTarget(data, snapshot) {
        if (!data || typeof data !== "object") {
            return { error: devVmText("vibe-dev-vm-lookup-invalid", "Invalid VM lookup response") };
        }
        if (data.success === false) {
            return { error: data.error || devVmText("vibe-dev-vm-lookup-failed", "VM lookup failed") };
        }
        if (!Array.isArray(data.vms)) {
            if (data.success === true) return { target: null, reason: "absent" };
            return { error: devVmText("vibe-dev-vm-lookup-invalid", "Invalid VM lookup response") };
        }
        var developmentRows = [];
        data.vms.forEach(function (row) {
            if (!row || typeof row !== "object") return;
            var env = String(row.env == null ? "" : row.env).trim().toLowerCase();
            if (env !== "development") return;
            if (row.project_id != null && String(row.project_id) !== snapshot.projectId) return;
            developmentRows.push(row);
        });
        if (!developmentRows.length) return { target: null, reason: "absent" };
        if (developmentRows.length > 1) return { target: null, reason: "ambiguous" };
        var row = developmentRows[0];
        var vmId = row.id == null ? "" : String(row.id);
        if (!vmId) return { target: null, reason: "missing-instance" };
        var container = row.container_name == null ? "" : String(row.container_name);
        if (snapshot.runtimeVmId && snapshot.runtimeVmId !== vmId) {
            return { target: null, reason: "unrelated", state: String(row.status || "") };
        }
        if (!snapshot.runtimeVmId && snapshot.runtimeContainer && container &&
            snapshot.runtimeContainer !== container) {
            return { target: null, reason: "unrelated", state: String(row.status || "") };
        }
        var status = String(row.status == null ? "" : row.status).trim().toLowerCase();
        if (status !== "running") {
            return { target: null, reason: "not-live", state: status || "unknown" };
        }
        return { target: { id: vmId, container: container, status: status, env: "development" } };
    }

    function reportDevVmReleaseFailure(snapshot, vmId, state, reason) {
        var normalizedState = String(state == null ? "" : state).trim().toLowerCase() || "unknown";
        var workspace = snapshot.workspaceName || snapshot.projectId;
        var detail = reason == null ? "" : String(reason);
        var runtime = AUTO_DEV_VM_RUNTIMES[snapshot.projectId];
        if (runtime && runtime.generation === snapshot.runtimeGeneration) {
            runtime.state = normalizedState;
        }
        var message = devVmText(
            "vibe-dev-workspace-stop-failed",
            "Could not stop the development workspace \"{workspace}\" (last known state: {state}). {reason}",
            { workspace: workspace, state: normalizedState, reason: detail }
        ).replace(/\s+$/, "");
        if (typeof showProjectsStatus === "function") showProjectsStatus(message);
        else if (typeof flashHint === "function") flashHint(message);
        if (typeof window.gbLogError === "function") {
            window.gbLogError(new Error(detail || "dev workspace stop failed"), "stopDevVm");
        } else if (typeof console !== "undefined" && console.error) {
            console.error("[gb-vibe] Development workspace stop failed:", detail);
        }
        return {
            ok: false,
            stopped: false,
            projectId: snapshot.projectId,
            workspaceName: workspace,
            vmId: vmId || snapshot.runtimeVmId || "",
            state: normalizedState,
            reason: detail || "stop-failed"
        };
    }

    function reconcileDevVmStop(snapshot, target, result) {
        if (!result || typeof result !== "object") {
            return reportDevVmReleaseFailure(snapshot, target.id, target.status,
                devVmText("vibe-dev-vm-stop-invalid", "Invalid VM stop response"));
        }
        if (result.success === false || (Number(result.http_status) || 0) >= 400) {
            var failedState = result.vm && result.vm.status ? String(result.vm.status) :
                (result.state || target.status);
            return reportDevVmReleaseFailure(snapshot, target.id, failedState,
                result.error || devVmText("vibe-dev-vm-stop-failed", "VM stop failed"));
        }
        var vm = result.vm;
        if (vm && vm.id != null && String(vm.id) !== target.id) {
            return reportDevVmReleaseFailure(snapshot, target.id, target.status,
                devVmText("vibe-dev-vm-stop-mismatch", "VM stop response named another instance"));
        }
        var finalState = vm && vm.status ? String(vm.status).trim().toLowerCase() : "stopped";
        if (finalState !== "stopped") {
            return reportDevVmReleaseFailure(snapshot, target.id, finalState || "unknown",
                devVmText("vibe-dev-vm-stop-unconfirmed", "The VM provider did not confirm that the instance stopped"));
        }
        var runtime = AUTO_DEV_VM_RUNTIMES[snapshot.projectId];
        if (runtime && runtime.generation === snapshot.runtimeGeneration) {
            runtime.state = "stopped";
            runtime.vmId = target.id;
            if (target.container) runtime.container = target.container;
        }
        AUTO_DEV_VM_RELEASED[snapshot.projectId] = {
            generation: snapshot.runtimeGeneration,
            vmId: target.id,
            container: target.container || "",
            state: "stopped",
            workspaceName: snapshot.workspaceName
        };
        return {
            ok: true,
            stopped: true,
            projectId: snapshot.projectId,
            workspaceName: snapshot.workspaceName,
            vmId: target.id,
            state: "stopped"
        };
    }

    function startDevVmRelease(snapshot, slot) {
        var pid = snapshot.projectId;
        function clearSlot() {
            if (AUTO_DEV_VM_IN_FLIGHT[pid] === slot) delete AUTO_DEV_VM_IN_FLIGHT[pid];
        }
        if (!devVmSnapshotGateOpen(snapshot)) {
            clearSlot();
            return Promise.resolve({ ok: true, stopped: false, reason: "stale", projectId: pid });
        }
        var listRequest;
        try {
            listRequest = vibeApi("/api/vibe/projects/" + encodeURIComponent(pid) + "/vms");
        } catch (listError) {
            clearSlot();
            return Promise.resolve(reportDevVmReleaseFailure(snapshot, snapshot.runtimeVmId, snapshot.lastKnownState || "unknown",
                (listError && listError.message) || String(listError)));
        }
        return Promise.resolve(listRequest).then(function (data) {
            if (!devVmSnapshotGateOpen(snapshot)) {
                clearSlot();
                return { ok: true, stopped: false, reason: "stale", projectId: pid };
            }
            var picked = selectDevelopmentVmTarget(data, snapshot);
            if (picked.error) {
                clearSlot();
                return reportDevVmReleaseFailure(snapshot, snapshot.runtimeVmId, snapshot.lastKnownState || "unknown", picked.error);
            }
            if (!picked.target) {
                clearSlot();
                return {
                    ok: true,
                    stopped: false,
                    reason: picked.reason || "no-live-development-vm",
                    state: picked.state || snapshot.lastKnownState || "",
                    projectId: pid,
                    workspaceName: snapshot.workspaceName
                };
            }
            var target = picked.target;
            if (!devVmSnapshotGateOpen(snapshot)) {
                clearSlot();
                return { ok: true, stopped: false, reason: "stale", projectId: pid };
            }
            slot.phase = "stopping";
            slot.target = target;
            var stopRequest;
            try {
                stopRequest = vibeApi("/api/vibe/vms/" + encodeURIComponent(target.id) + "/stop", { method: "POST" });
            } catch (stopError) {
                clearSlot();
                return reportDevVmReleaseFailure(snapshot, target.id, target.status,
                    (stopError && stopError.message) || String(stopError));
            }
            return Promise.resolve(stopRequest).then(function (result) {
                clearSlot();
                return reconcileDevVmStop(snapshot, target, result);
            }, function (stopError) {
                clearSlot();
                return reportDevVmReleaseFailure(snapshot, target.id, target.status,
                    (stopError && stopError.message) || String(stopError));
            });
        }, function (listError) {
            clearSlot();
            return reportDevVmReleaseFailure(snapshot, snapshot.runtimeVmId, snapshot.lastKnownState || "unknown",
                (listError && listError.message) || String(listError));
        });
    }

    function releaseDevVmSnapshot(snapshot) {
        if (!snapshot || !snapshot.projectId) {
            return Promise.resolve({ ok: true, stopped: false, reason: "no-project" });
        }
        var pid = snapshot.projectId;
        var released = AUTO_DEV_VM_RELEASED[pid];
        if (released && released.generation === snapshot.runtimeGeneration) {
            return Promise.resolve({
                ok: true,
                stopped: true,
                alreadyStopped: true,
                projectId: pid,
                workspaceName: snapshot.workspaceName,
                vmId: released.vmId,
                state: "stopped"
            });
        }
        var existing = AUTO_DEV_VM_IN_FLIGHT[pid];
        if (existing && existing.snapshot.runtimeGeneration === snapshot.runtimeGeneration) {
            if (existing.phase === "stopping" ||
                (existing.snapshot.epoch === snapshot.epoch && existing.snapshot.mode === snapshot.mode)) {
                return existing.promise;
            }
            var chainedSlot = { snapshot: snapshot, phase: "listing", promise: null };
            var chained = existing.promise.then(function () {
                return startDevVmRelease(snapshot, chainedSlot);
            }, function () {
                return startDevVmRelease(snapshot, chainedSlot);
            });
            chainedSlot.promise = chained;
            AUTO_DEV_VM_IN_FLIGHT[pid] = chainedSlot;
            return chained;
        }
        var slot = { snapshot: snapshot, phase: "listing", promise: null };
        var promise = startDevVmRelease(snapshot, slot);
        slot.promise = promise;
        AUTO_DEV_VM_IN_FLIGHT[pid] = slot;
        return promise;
    }
