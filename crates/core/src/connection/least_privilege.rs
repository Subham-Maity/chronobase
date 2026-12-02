//! Least-privilege backup user script generator for PostgreSQL and MongoDB (`P1-17`).

use crate::connection::DbKind;

/// Generates a least-privilege SQL or MongoDB script creating a read-only backup user.
pub fn generate_least_privilege_script(db_type: DbKind, username: &str, database: &str) -> String {
    let user = if username.trim().is_empty() {
        "chronobase_backup"
    } else {
        username.trim()
    };
    let db = if database.trim().is_empty() {
        "app"
    } else {
        database.trim()
    };

    match db_type {
        DbKind::Postgres => format!(
            "-- Run as PostgreSQL superuser on database `{db}`:\n\
             CREATE ROLE {user} WITH LOGIN PASSWORD 'CHANGE_ME_STRONG_PASSWORD';\n\
             GRANT CONNECT ON DATABASE \"{db}\" TO {user};\n\
             GRANT USAGE ON SCHEMA public TO {user};\n\
             GRANT SELECT ON ALL TABLES IN SCHEMA public TO {user};\n\
             GRANT SELECT ON ALL SEQUENCES IN SCHEMA public TO {user};\n\
             ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO {user};\n\
             ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON SEQUENCES TO {user};"
        ),
        DbKind::Mongodb => format!(
            "// Run in mongosh as admin:\n\
             db.getSiblingDB(\"admin\").createUser({{\n\
               user: \"{user}\",\n\
               pwd: \"CHANGE_ME_STRONG_PASSWORD\",\n\
               roles: [\n\
                 {{ role: \"backup\", db: \"admin\" }},\n\
                 {{ role: \"read\", db: \"{db}\" }}\n\
               ]\n\
             }});"
        ),
        DbKind::Mysql => format!(
            "-- Run as MySQL root/admin:\n\
             CREATE USER '{user}'@'%' IDENTIFIED BY 'CHANGE_ME_STRONG_PASSWORD';\n\
             GRANT SELECT, LOCK TABLES, SHOW VIEW, TRIGGER ON `{db}`.* TO '{user}'@'%';\n\
             FLUSH PRIVILEGES;"
        ),
        DbKind::Sqlite => {
            "-- SQLite uses local filesystem permissions (0600 recommended).".to_string()
        }
        DbKind::Redis => format!(
            "# Redis ACL least-privilege backup user (Redis 6+):\n\
             ACL SETUSER {user} on >CHANGE_ME_STRONG_PASSWORD +ping +bgsave +info"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_postgres_and_mongo_scripts() {
        let pg = generate_least_privilege_script(DbKind::Postgres, "cb_ro", "ledger");
        assert!(pg.contains("CREATE ROLE cb_ro"));
        assert!(pg.contains("GRANT SELECT ON ALL TABLES"));

        let mg = generate_least_privilege_script(DbKind::Mongodb, "cb_ro", "ledger");
        assert!(mg.contains("role: \"backup\""));
        assert!(mg.contains("db: \"ledger\""));
    }
}
