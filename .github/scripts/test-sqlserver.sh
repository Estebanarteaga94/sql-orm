#!/usr/bin/env bash
set -euo pipefail

connection=${SQL_ORM_TEST_CONNECTION_STRING:-}
if [[ -z ${connection//[[:space:]]/} ]]; then
    echo 'SQL_ORM_TEST_CONNECTION_STRING must identify a disposable test database.' >&2
    exit 1
fi

run_case() {
    local package=$1 suite=$2 case_name=$3
    shift 3
    local log
    log=$(mktemp)
    if cargo test --locked -p "$package" --test "$suite" "$@" "$case_name" -- \
        --exact --include-ignored --format pretty >"$log" 2>&1 &&
        grep -Fxq "test $case_name ... ok" "$log"; then
        rm -f "$log"
        echo "Passed $package/$suite/$case_name"
        if [[ -n ${GITHUB_STEP_SUMMARY:-} ]]; then
            echo "- Passed \`$package/$suite/$case_name\`" >> "$GITHUB_STEP_SUMMARY"
        fi
    else
        cat "$log" >&2
        rm -f "$log"
        echo "Missing or failed SQL Server case: $case_name" >&2
        return 1
    fi
}

run_case sql-orm stage5_public_crud public_dbset_crud_api_roundtrips_against_real_sql_server
run_case sql-orm composite_crud pk001_named_keys_roundtrip
run_case sql-orm composite_crud pk002_tracked_composite_keys_and_rollback
run_case sql-orm stage5_public_crud public_dbcontext_transaction_commits_on_ok
run_case sql-orm stage5_public_crud public_dbcontext_transaction_rolls_back_on_err
run_case sql-orm stage5_public_crud public_dbcontext_pool_transaction_commits_and_rolls_back --features pool-bb8
run_case sql-orm stage21_tracking_runtime public_save_changes_preserves_tenant_and_audit_runtime_values
run_case sql-orm stage20_navigation_runtime navigation_runtime_loads_graph_shapes_against_real_sql_server
run_case sql-orm stage20_navigation_runtime val004_certifies_policy_scoped_graphs_and_groups
run_case sql-orm stage5_public_crud qry005_first_returns_none_or_the_first_row_of_the_requested_page
run_case sql-orm-tiberius sqlserver_integration val002_overflow_skips_mapping_and_allows_reuse
run_case sql-orm stage17_raw_sql sql003_checked_query_binds_arguments_and_maps_rows --features static-sql
run_case sql-orm stage5_public_crud qry008_roundtrips_inclusion_exclusion_and_quoted_text
run_case sql-orm stage21_graph_runtime rel003_generated_graph_keys_survive_only_committed_writes
run_case sql-orm stage21_graph_runtime rel004_add_tracked_inserts_native_lines_and_preserves_customer
run_case sql-orm stage21_graph_runtime rel005_edit_filtered_native_graph
run_case sql-orm stage21_graph_runtime rel006_insert_returns_atomic_order_graph --features pool-bb8
run_case sql-orm stage21_graph_runtime qry001_nullable_fk_filters_return_complementary_rows
run_case sql-orm stage21_tracking_runtime qry003_aliased_reads_preserve_tenant_isolation_and_visibility
run_case sql-orm stage24_public_aggregations public_aggregation_api_roundtrips_against_real_sql_server
run_case sql-orm-cli external_catalog external_view_shape_roundtrips_and_detects_drift

# Exercise explicit Navigation/Collection changes alongside native graph writes.
run_case sql-orm stage21_graph_runtime public_save_changes_persists_graph_dependent_insert_and_fk_move
run_case sql-orm stage21_graph_runtime public_save_changes_persists_optional_relationship_removal_as_null
run_case sql-orm stage21_graph_runtime public_save_changes_rejects_required_relationship_removal_before_sql
run_case sql-orm stage21_graph_runtime public_save_changes_rejects_conflicting_relationship_assignments_before_sql
run_case sql-orm external_configuration map004_mapped_and_derived_queries_return_the_same_rows
run_case sql-orm external_crud map005_crud_returns_generated_values_and_rolls_back
run_case sql-orm generated_defaults generated_uuid_and_time_are_returned_on_insert
run_case sql-orm value_conversion converted_customer_roundtrips_on_sql_server
run_case sql-orm mapped_inputs mapped_inputs_preserve_omitted_fields
run_case sql-orm external_policies map006_scopes_mapped_writes_and_exports_policy_columns
run_case sql-orm external_relationships map009_constraints_apply_without_loading_navigations
run_case sql-orm foreign_key_queries map010_query_parity
run_case sql-orm external_relationships map011_loads_external_navigations
run_case sql-orm mapped_tracking map007_tracks_nested_edits_once_per_map
cargo run --locked -p sql-orm --example order_graph
