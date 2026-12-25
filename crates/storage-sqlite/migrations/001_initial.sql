CREATE TABLE schema_migrations (
 version INTEGER PRIMARY KEY, name TEXT NOT NULL, checksum TEXT NOT NULL,
 applied_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE cases (
 id INTEGER PRIMARY KEY, title TEXT NOT NULL, archived INTEGER NOT NULL DEFAULT 0,
 created_at INTEGER NOT NULL DEFAULT (unixepoch()), updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE artifacts (
 id INTEGER PRIMARY KEY, case_id INTEGER NOT NULL REFERENCES cases,
 size_bytes INTEGER NOT NULL, sha256 TEXT NOT NULL, managed_key TEXT NOT NULL UNIQUE,
 UNIQUE(case_id,id), UNIQUE(case_id,size_bytes,sha256)
);
CREATE TABLE jobs (
 id INTEGER PRIMARY KEY, case_id INTEGER NOT NULL REFERENCES cases,
 name TEXT NOT NULL, size_bytes INTEGER NOT NULL, progress INTEGER NOT NULL DEFAULT 0,
 state TEXT NOT NULL CHECK(state IN ('copying','verifying','cancelling','completed','duplicate','cancelled','failed')),
 error_code TEXT, created_at INTEGER NOT NULL DEFAULT (unixepoch()),
 file_key TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
 UNIQUE(case_id,id)
);
CREATE INDEX jobs_by_case ON jobs(case_id,id DESC);
CREATE TABLE artifact_imports (
 case_id INTEGER NOT NULL, job_id INTEGER PRIMARY KEY, artifact_id INTEGER NOT NULL,
 imported_at INTEGER NOT NULL DEFAULT (unixepoch()),
 FOREIGN KEY(case_id,job_id) REFERENCES jobs(case_id,id),
 FOREIGN KEY(case_id,artifact_id) REFERENCES artifacts(case_id,id)
);
