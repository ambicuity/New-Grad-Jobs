"""Matcher inputs outside the shared title matrix and production boundary tests."""

from ngj.filters import has_new_grad_signal, has_track_signal


def test_malformed_titles_and_empty_terms_never_match() -> None:
    for match in (has_new_grad_signal, has_track_signal):
        for title in (None, 123, float("nan"), "", "  "):
            assert not match(title, ["nan", "none", "123"]), title
        for terms in (None, "software", [], ["", "  "]):
            assert not match("Software Engineer", terms), terms
        assert match("Software Engineer", [None, 123, "software"])


def test_literal_phrases_and_case_folding() -> None:
    terms = ["graduate", "entry-level", "u+1"]
    assert has_new_grad_signal("ENTRY-LEVEL Developer", terms)
    assert not has_new_grad_signal("Reentry-Level Developer", terms)
    assert not has_new_grad_signal("Entry Level Developer", terms)
    assert has_new_grad_signal("U+1", terms)
    assert not has_new_grad_signal("uu1", terms)
    assert has_track_signal("Développeur Logiciel", ["développeur"])


def test_unspaced_scripts_allow_substrings_only_for_tracks() -> None:
    assert has_new_grad_signal("新卒", ["新卒"])
    assert not has_new_grad_signal("新卒エンジニア", ["新卒"])
    assert has_track_signal("データサイエンティスト", ["データ"])


def test_track_special_cases() -> None:
    assert has_track_signal("Networking Engineer", ["network"])
    assert not has_track_signal("Associate, Network Contracting", ["network"])
    assert has_track_signal("Embedded C/C++ Developer", ["c"])
    assert not has_track_signal("Cloud Engineer", ["c"])


def test_matchers_find_final_term_in_long_input() -> None:
    title = "x" * 10000 + " Software Engineer, New Grad"
    terms = [f"track{i}" for i in range(100)]
    assert has_track_signal(title, [*terms, "software"])
    assert has_new_grad_signal(title, [*terms, "new grad"])
