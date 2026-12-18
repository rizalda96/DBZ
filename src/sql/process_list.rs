//! What each server says its sessions are running, for the Server Monitor. Every server
//! gives the same columns: Id, User, Host, Database, State, Started, Seconds, Query.

/// The columns of a process list, in order.
#[cfg(test)]
const COLUMNS: [&str; 8] = ["Id", "User", "Host", "Database", "State", "Started", "Seconds", "Query"];

/// `pg_stat_activity`: client sessions only. Seconds counts from the start of the running
/// query, or from when an idle session went idle.
pub(super) fn postgres(hide_empty: bool) -> String {
    let busy = if hide_empty { " AND COALESCE(query, '') <> ''" } else { "" };
    format!(
        "SELECT pid AS \"Id\", usename AS \"User\", COALESCE(client_hostname, host(client_addr), 'local') AS \"Host\", datname AS \"Database\", \
         COALESCE(state, '') || COALESCE(' (' || wait_event_type || ': ' || wait_event || ')', '') AS \"State\", \
         to_char(query_start, 'YYYY-MM-DD HH24:MI:SS') AS \"Started\", \
         EXTRACT(EPOCH FROM now() - CASE WHEN state = 'active' THEN query_start ELSE state_change END)::bigint AS \"Seconds\", \
         query AS \"Query\" \
         FROM pg_stat_activity WHERE backend_type = 'client backend' AND pid <> pg_backend_pid(){busy} ORDER BY 7 DESC NULLS LAST"
    )
}

/// `information_schema.PROCESSLIST`, which MySQL 5.x, 8 and MariaDB all have.
/// MySQL keeps no statement for a sleeping session, so hiding the empty ones hides those.
pub(super) fn mysql(hide_empty: bool) -> String {
    let busy = if hide_empty { " AND INFO IS NOT NULL" } else { "" };
    format!(
        "SELECT ID AS `Id`, USER AS `User`, HOST AS `Host`, DB AS `Database`, \
         CONCAT(COMMAND, IF(STATE IS NULL OR STATE = '', '', CONCAT(' (', STATE, ')'))) AS `State`, \
         DATE_FORMAT(NOW() - INTERVAL TIME SECOND, '%Y-%m-%d %H:%i:%s') AS `Started`, TIME AS `Seconds`, INFO AS `Query` \
         FROM information_schema.PROCESSLIST WHERE ID <> CONNECTION_ID(){busy} ORDER BY TIME DESC"
    )
}

/// User sessions with the request each runs; an idle one shows the last statement it ran.
pub(super) fn mssql(hide_empty: bool) -> String {
    let busy = if hide_empty { " AND t.text IS NOT NULL" } else { "" };
    format!(
        "SELECT s.session_id AS [Id], s.login_name AS [User], s.host_name AS [Host], DB_NAME(COALESCE(r.database_id, s.database_id)) AS [Database], \
         COALESCE(r.status + COALESCE(N' (' + r.wait_type + N')', N''), s.status) AS [State], \
         CONVERT(varchar(19), COALESCE(r.start_time, s.last_request_start_time), 120) AS [Started], \
         DATEDIFF(second, COALESCE(r.start_time, s.last_request_end_time), GETDATE()) AS [Seconds], t.text AS [Query] \
         FROM sys.dm_exec_sessions s LEFT JOIN sys.dm_exec_requests r ON r.session_id = s.session_id \
         OUTER APPLY (SELECT TOP 1 c.most_recent_sql_handle FROM sys.dm_exec_connections c WHERE c.session_id = s.session_id) c \
         OUTER APPLY sys.dm_exec_sql_text(COALESCE(r.sql_handle, c.most_recent_sql_handle)) t \
         WHERE s.is_user_process = 1 AND s.session_id <> @@SPID{busy} ORDER BY 7 DESC"
    )
}

#[cfg(test)]
mod tests {
    use super::{mssql, mysql, postgres, COLUMNS};

    #[test]
    fn every_server_gives_the_same_columns_without_this_session() {
        type List = (fn(bool) -> String, [char; 2], &'static str, &'static str);
        let lists: [List; 3] = [
            (postgres, ['"', '"'], "pg_backend_pid()", "COALESCE(query, '') <> ''"),
            (mysql, ['`', '`'], "CONNECTION_ID()", "INFO IS NOT NULL"),
            (mssql, ['[', ']'], "@@SPID", "t.text IS NOT NULL"),
        ];
        for (list, [open, close], own, busy) in lists {
            for hide_empty in [true, false] {
                let sql = list(hide_empty);
                let order: Vec<Option<usize>> = COLUMNS.iter().map(|c| sql.find(&format!("AS {open}{c}{close}"))).collect();
                assert!(order.iter().all(Option::is_some), "{sql}");
                assert!(order.windows(2).all(|w| w[0] < w[1]), "{sql}");
                assert!(sql.contains(own), "{sql}");
                assert_eq!(sql.contains(busy), hide_empty, "{sql}");
                assert!(!sql.contains("state <> 'idle'"), "idle sessions that ran a query stay: {sql}");
            }
        }
    }
}
