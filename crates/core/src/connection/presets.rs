//! Cloud database provider connection presets (P3-21).

use crate::connection::DbKind;

/// Ready-to-use connection template for managed cloud databases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudPreset {
    /// Short preset identifier.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Target database engine.
    pub db_type: DbKind,
    /// Placeholder URL showing recommended SSL/driver flags.
    pub url_template: &'static str,
    /// Operator notes (pooler warnings, TLS flags, etc.).
    pub notes: &'static str,
}

/// Returns built-in templates for popular managed PostgreSQL, MongoDB, MySQL, and Redis providers.
pub fn cloud_provider_presets() -> &'static [CloudPreset] {
    &[
        CloudPreset {
            id: "neon",
            name: "Neon PostgreSQL",
            db_type: DbKind::Postgres,
            url_template: "postgresql://user:pass@ep-example.us-east-2.aws.neon.tech/neondb?sslmode=require",
            notes: "Use the direct (non-pooler) endpoint for pg_dump.",
        },
        CloudPreset {
            id: "supabase",
            name: "Supabase PostgreSQL",
            db_type: DbKind::Postgres,
            url_template: "postgresql://postgres:pass@db.projectref.supabase.co:5432/postgres?sslmode=require",
            notes: "Use direct port 5432 instead of Supavisor pooler port 6543.",
        },
        CloudPreset {
            id: "rds_pg",
            name: "AWS RDS PostgreSQL",
            db_type: DbKind::Postgres,
            url_template: "postgresql://user:pass@mydb.123456.us-east-1.rds.amazonaws.com:5432/postgres?sslmode=verify-full",
            notes: "Download AWS RDS CA bundle and set PGSSLROOTCERT for verify-full.",
        },
        CloudPreset {
            id: "atlas",
            name: "MongoDB Atlas",
            db_type: DbKind::Mongodb,
            url_template: "mongodb+srv://user:pass@cluster0.xxxxx.mongodb.net/mydb",
            notes: "TLS is enabled automatically for mongodb+srv:// connections.",
        },
        CloudPreset {
            id: "planetscale",
            name: "PlanetScale / Cloud MySQL",
            db_type: DbKind::Mysql,
            url_template: "mysql://user:pass@aws.connect.psdb.cloud:3306/mydb?ssl-mode=VERIFY_IDENTITY",
            notes: "Uses mysqldump --single-transaction.",
        },
        CloudPreset {
            id: "upstash",
            name: "Upstash / Cloud Redis",
            db_type: DbKind::Redis,
            url_template: "rediss://default:pass@example.upstash.io:6379",
            notes: "Uses rediss:// TLS and redis-cli --rdb.",
        },
    ]
}
