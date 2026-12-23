use super::{finite_used_percent, UsageSnapshot, UsageWindow};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeyQuota {
    key_id: String,
    account_label: String,
    fetched_at: i64,
    historical: bool,
    five_hour: Option<f64>,
    one_week: Option<f64>,
}

fn window_shares(
    connection: &Connection,
    account: &str,
    window: Option<&UsageWindow>,
    fetched_at: i64,
    now: i64,
    single_account: bool,
) -> rusqlite::Result<(BTreeMap<String, f64>, bool)> {
    let mut shares = BTreeMap::new();
    let Some(window) = window else {
        return Ok((shares, false));
    };
    let (Some(reset), Some(used)) = (window.reset_at, finite_used_percent(window)) else {
        return Ok((shares, false));
    };
    if reset <= now || window.window_seconds <= 0 {
        return Ok((shares, false));
    }
    // Calls and token counts are separate events. Match only completed token
    // events up to the quota snapshot, including keys since removed.
    let mut statement = connection.prepare_cached(
        "SELECT key_id, SUM(tokens), MAX(account_id IS NULL) FROM api_proxy_usage_events
         WHERE (account_id = ?1 OR (?4 AND account_id IS NULL))
           AND timestamp >= ?2 AND timestamp <= ?3
           AND tokens > 0 AND key_id IS NOT NULL GROUP BY key_id",
    )?;
    let rows = statement.query_map(
        params![
            account,
            reset - window.window_seconds,
            fetched_at.min(now),
            single_account
        ],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, bool>(2)?,
            ))
        },
    )?;
    let mut total = 0.0;
    let mut historical = false;
    for row in rows {
        let (id, tokens, inferred) = row?;
        historical |= inferred;
        total += tokens;
        shares.insert(id, tokens);
    }
    for tokens in shares.values_mut() {
        *tokens = used * (*tokens / total);
    }
    Ok((shares, historical))
}

pub(super) fn query(
    connection: &Connection,
    accounts: Vec<(String, String, UsageSnapshot)>,
    single_account: bool,
    now: i64,
) -> rusqlite::Result<Vec<KeyQuota>> {
    let mut result = Vec::new();
    for (account, label, usage) in accounts {
        // The account mapper may put the same nearest window in both slots.
        let shares = |seconds| {
            let window = [usage.five_hour.as_ref(), usage.one_week.as_ref()]
                .into_iter()
                .flatten()
                .find(|w| w.window_seconds == seconds);
            window_shares(
                connection,
                &account,
                window,
                usage.fetched_at,
                now,
                single_account,
            )
        };
        let (short, short_history) = shares(18_000)?;
        let (week, week_history) = shares(604_800)?;
        let keys = short
            .keys()
            .chain(week.keys().filter(|id| !short.contains_key(*id)));
        for id in keys {
            result.push(KeyQuota {
                key_id: id.clone(),
                account_label: label.clone(),
                fetched_at: usage.fetched_at,
                historical: short_history || week_history,
                five_hour: short.get(id).copied(),
                one_week: week.get(id).copied(),
            });
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_proxy_key_quota_single_account_weekly_history() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE api_proxy_usage_events(account_id TEXT, key_id TEXT, timestamp INTEGER, tokens INTEGER);
            INSERT INTO api_proxy_usage_events VALUES
            (NULL,'first',100,100), (NULL,'second',101,300);").unwrap();
        let w = UsageWindow {
            reset_at: Some(604800),
            window_seconds: 604800,
            used_percent: 50.0,
        };
        let snapshot = UsageSnapshot {
            fetched_at: 120,
            plan_type: None,
            five_hour: Some(w.clone()),
            one_week: Some(w),
            credits: None,
            reset_credits: None,
        };
        let accounts = vec![("a".into(), "test".into(), snapshot)];
        assert!(query(&db, accounts.clone(), false, 130).unwrap().is_empty());
        let result = query(&db, accounts, true, 130).unwrap();
        assert_eq!(result.len(), 2);
        assert!(result
            .iter()
            .all(|row| row.historical && row.five_hour.is_none()));
        assert_eq!(format!("{:.2}", result[0].one_week.unwrap()), "12.50");
        assert_eq!(format!("{:.2}", result[1].one_week.unwrap()), "37.50");
    }

    #[test]
    fn api_proxy_key_quota_scopes_account_window_and_snapshot() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE api_proxy_usage_events(account_id TEXT, key_id TEXT, timestamp INTEGER, tokens INTEGER);
            INSERT INTO api_proxy_usage_events VALUES
            ('a','left',100,10), ('a','right',150,30), ('a','left',99,60),
            ('a','right',151,500), ('b','left',150,500), (NULL,'left',150,500);").unwrap();
        let mut w = UsageWindow {
            reset_at: Some(200),
            window_seconds: 100,
            used_percent: 40.0,
        };
        let shares = window_shares(&db, "a", Some(&w), 150, 160, false)
            .unwrap()
            .0;
        assert_eq!(shares["left"], 10.0);
        assert_eq!(shares["right"], 30.0);
        w.window_seconds = 200;
        assert_eq!(
            window_shares(&db, "a", Some(&w), 150, 160, false)
                .unwrap()
                .0["left"],
            28.0
        );
        assert!(window_shares(&db, "a", Some(&w), 150, 200, false)
            .unwrap()
            .0
            .is_empty());
        assert!(window_shares(&db, "a", None, 150, 160, false)
            .unwrap()
            .0
            .is_empty());
    }
}
