CREATE TABLE experiences (
    id INTEGER PRIMARY KEY,
    revision INTEGER NOT NULL DEFAULT 1,
    topic TEXT NOT NULL,
    symptom TEXT NOT NULL,
    cause TEXT NOT NULL,
    solution TEXT NOT NULL,
    updated INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX experiences_by_topic ON experiences(topic, updated DESC, id DESC);
CREATE INDEX experiences_recent ON experiences(updated DESC, id DESC);
CREATE TABLE experience_schema (checksum TEXT NOT NULL);
