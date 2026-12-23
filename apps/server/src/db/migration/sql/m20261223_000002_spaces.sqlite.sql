-- Shares that stay open, and shares their visitors may add to.
--
-- `space` is a share its owner keeps: no end date, whatever the longest lifetime
-- of the instance is. A column and not "`expires_at` is NULL", because a share
-- made on an instance without a default lifetime has no end date either, and
-- nobody asked for that one to be kept.
--
-- `contributions` lets whoever can open the share add files to it. The two are
-- independent: an album for one evening may well end in a week.
ALTER TABLE shares ADD COLUMN space BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE shares ADD COLUMN contributions BOOLEAN NOT NULL DEFAULT FALSE;

-- Whether a visitor added the file, and who they said they were. Nobody checked
-- the name.
ALTER TABLE file_shares ADD COLUMN contributed BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE file_shares ADD COLUMN added_by TEXT;

-- The same for a file still arriving, whose name travels in `sender_name`, and
-- the file it takes the place of. Not a foreign key: the owner may delete that
-- one meanwhile, and what is arriving is then simply added.
ALTER TABLE uploads ADD COLUMN contributed BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE uploads ADD COLUMN replaces TEXT;
