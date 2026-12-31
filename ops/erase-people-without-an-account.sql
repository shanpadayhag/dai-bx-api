DO $$
DECLARE
    erased_people_count bigint;
BEGIN
    IF NOT EXISTS (SELECT FROM accounts.users) THEN
        RAISE EXCEPTION 'Accounts has nobody in it, so nobody was erased from DaiBX';
    END IF;

    INSERT INTO public.security_events (id, event_type, subject_ref, details)
    SELECT gen_random_uuid(), 'account_deleted', daibx_person.security_ref, '{"erased_by": "restore"}'
    FROM public.users AS daibx_person
    WHERE NOT EXISTS (SELECT FROM accounts.users AS account WHERE account.id = daibx_person.id);

    DELETE FROM public.users AS daibx_person
    WHERE NOT EXISTS (SELECT FROM accounts.users AS account WHERE account.id = daibx_person.id);
    GET DIAGNOSTICS erased_people_count = ROW_COUNT;

    RAISE NOTICE 'Erased % people who no longer have an account', erased_people_count;
END
$$;
