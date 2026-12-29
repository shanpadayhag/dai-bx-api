ALTER TABLE board_lists
    ADD COLUMN on_enter text CHECK (on_enter IN ('start_clock', 'complete_tasks')),
    ADD COLUMN stops_clock_on_leave boolean NOT NULL DEFAULT false;

ALTER TABLE card_moves
    ADD COLUMN effects jsonb CHECK (jsonb_typeof(effects) = 'object'),
    DROP CONSTRAINT card_moves_reason_check,
    ADD CONSTRAINT card_moves_reason_check CHECK (
        reason IN ('by_hand', 'schedule', 'started', 'finished', 'archived_idle', 'archived_by_hand', 'restored', 'undone')
    );
