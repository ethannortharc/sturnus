//! What a conversation, or a file, is shown as (web/show.js and the kinds that stand in its table; docs/design/briefs/75):
//! the page's own scripts over a page of the tests' own, one scene a run. What the deck itself answers a conversation's page
//! with is in tests/kept.rs, and what lies in a project's folder in tests/files.rs.

use serde_json::json;

mod page;

fn scene(script: &str, name: &str) {
    if let Some(done) = page::page(script, json!({"scene": name})) {
        assert_eq!(done, "ok", "{script} {name}");
    }
}

#[test]
fn each_thing_comes_to_its_kind_and_a_plugin_brings_kinds_of_its_own() {
    scene("show_page.js", "kinds");
}

#[test]
fn what_cannot_be_drawn_says_why_under_its_source() {
    scene("show_page.js", "fails");
}

#[test]
fn an_answer_that_comes_late_is_not_written_over_another_conversation() {
    scene("show_page.js", "turns");
}

#[test]
fn what_is_drawn_before_its_step_is_done_follows_what_comes_of_it() {
    scene("show_page.js", "waits");
}

#[test]
fn one_stands_where_one_was_in_a_conversation() {
    scene("show_page.js", "stands");
}

#[test]
fn a_step_says_what_came_of_it() {
    scene("show_page.js", "steps");
}

#[test]
fn a_file_is_asked_for_in_parts_and_its_words_are_read_as_they_were_written() {
    scene("show_page.js", "things");
}

#[test]
fn a_file_opens_beside_the_page_and_leads_back() {
    scene("show_page.js", "panel");
}

#[test]
fn a_page_an_agent_made_is_shut_in_and_remembers_what_it_was_left_with() {
    scene("show_page.js", "pages");
}

#[test]
fn a_page_has_the_width_codex_gives_it_and_is_drawn_smaller_where_it_needs_more() {
    scene("show_page.js", "widths");
}

#[test]
fn a_page_is_as_high_as_it_is_and_nothing_of_it_is_out_of_reach() {
    scene("show_page.js", "heights");
}

#[test]
fn a_page_s_own_files_are_put_into_it_and_what_is_missing_is_said() {
    scene("show_page.js", "parts");
}

#[test]
fn the_source_of_a_thing_takes_its_place_and_gives_it_back() {
    scene("show_page.js", "sources");
}

#[test]
fn a_table_is_read_and_put_in_order() {
    scene("show_page.js", "tables");
}

#[test]
fn a_chart_is_drawn_from_figures_given_in_any_shape() {
    scene("show_page.js", "figures");
}

#[test]
fn an_archive_is_read_as_far_as_there_is_room_and_says_what_it_cannot() {
    scene("office_page.js", "archives");
}

#[test]
fn figures_are_written_as_excel_writes_them() {
    scene("office_page.js", "figures");
}

#[test]
fn a_workbook_shows_its_cells_as_excel_does() {
    scene("office_page.js", "workbook");
}

#[test]
fn a_formula_comes_to_what_excel_makes_of_it_or_is_shown_as_it_is() {
    scene("office_page.js", "formulas");
}

#[test]
fn a_chart_of_an_office_file_has_every_series_and_every_ring() {
    scene("office_page.js", "charts");
}

#[test]
fn slides_are_laid_out_as_powerpoint_lays_them() {
    scene("office_page.js", "slides");
}

#[test]
fn a_notebook_shows_its_code_and_what_came_of_it() {
    scene("office_page.js", "notebook");
}

#[test]
fn an_archive_is_a_list_whose_files_open() {
    scene("office_page.js", "lists");
}

#[test]
fn a_document_that_cannot_be_laid_out_gives_its_words() {
    scene("office_page.js", "words");
}
