/// Sets the VM status and settles only the unapplied interval in one statement.
/// The `FOR UPDATE OF vm` row lock makes competing sampler/stop transactions
/// read the same checkpoint and settle each interval once. The insert guard
/// requires `account_running_time`, a previously running row, and a checkpoint
/// strictly before the observation; the update advances the checkpoint while
/// running and clears it otherwise so downtime is never charged.
pub(crate) const RECORD_OBSERVATION_SQL: &str = "WITH sample AS (
        SELECT vm.id, vm.project_id, vm.env, vm.status, vm.usage_checkpoint_at,
               COALESCE(project.org_id, vm.org_id) AS org_id
        FROM vm_instances AS vm
        LEFT JOIN vibe_projects AS project ON project.id = vm.project_id
        WHERE vm.id = $1 FOR UPDATE OF vm
     ), settled AS (
        INSERT INTO metering_usage
            (org_id, project_id, env, meter, amount, period_start, period_end, vm_instance_id)
        SELECT org_id, project_id, env, $6,
               EXTRACT(EPOCH FROM ($5 - usage_checkpoint_at))::float8 / 3600.0,
               usage_checkpoint_at, $5, id
        FROM sample
        WHERE $4 AND status = 'running' AND usage_checkpoint_at < $5
     )
     UPDATE vm_instances AS vm
     SET status = $2, error = $3,
         updated_at = CASE WHEN vm.status IS DISTINCT FROM $2
                                OR vm.error IS DISTINCT FROM $3 THEN $5 ELSE updated_at END,
         usage_checkpoint_at = CASE WHEN $2 = 'running'
             THEN GREATEST($5, sample.usage_checkpoint_at) ELSE NULL END
     FROM sample WHERE vm.id = sample.id";
