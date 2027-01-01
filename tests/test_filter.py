"""Integration coverage for the curated filter and shipped cohort and exclusion lists."""

from datetime import UTC, datetime, timedelta
from functools import cache
from pathlib import Path
from typing import Any

import pytest
import yaml

from ngj.filters import filter_jobs, is_internship_title, is_title_excluded, partition_jobs

NOW = datetime(2026, 9, 24, 12, tzinfo=UTC)


@pytest.fixture(autouse=True)
def _freeze_clock(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr("ngj.dates.utc_now", lambda: NOW)


@cache
def _shipped() -> dict[str, Any]:
    return yaml.safe_load((Path(__file__).resolve().parents[1] / "config.yml").read_text(encoding="utf-8"))


def _make_job(
    title="Software Engineer, New Grad",
    company="Acme Corp",
    location="San Francisco, CA",
    url="https://example.com/job/1",
    posted_at=None,
    description="",
    source="Greenhouse",
):
    """Factory helper to create minimal valid job dicts for tests."""
    if posted_at is None:
        posted_at = NOW.isoformat()
    return {
        "title": title,
        "company": company,
        "location": location,
        "url": url,
        "posted_at": posted_at,
        "description": description,
        "source": source,
    }


def _default_config():
    """Return a minimal config matching the production structure."""
    return {
        "filtering": {
            "max_age_days": 7,
            "new_grad_signals": ["new grad", "entry level", "junior", "associate", "0-1 years"],
            "exclusion_signals": ["senior", "staff", "principal", "director", "manager", "lead", "vp", "intern"],
            "track_signals": ["software", "engineer", "developer"],
            "locations": ["usa", "us", "united states", "remote"],
            "min_title_length": 5,
        }
    }


def test_mixed_batch_keeps_only_eligible_jobs_in_input_order() -> None:
    jobs = [
        _make_job(title="Entry Level Backend Engineer", location="Toronto, Canada"),
        _make_job(title="SeNiOr Software Engineer New Grad"),
        _make_job(title="Junior Software Engineer", location="Remote - Germany"),
        _make_job(title="New Grad Program", location=None),  # strong signal needs no track
        _make_job(title="Junior Analyst"),  # weak signal needs a track
        _make_job(title="Software Engineer"),  # track alone is insufficient
        _make_job(title="Junior Software Engineer", location="Remote - US"),
        _make_job(posted_at=(NOW - timedelta(days=8)).isoformat()),
        _make_job(title="软件工程师 New Grad", location="Bangalore, India"),
        _make_job(title="Software Engineer Intern, New Grad"),
    ]
    assert filter_jobs(jobs, _default_config()) == [jobs[0], jobs[3], jobs[6], jobs[8]]


def test_missing_or_blank_titles_are_rejected() -> None:
    missing = _make_job()
    del missing["title"]
    jobs = [missing, *(_make_job(title=t) for t in (None, "", "   "))]
    assert filter_jobs(jobs, _default_config()) == []


class TestFilterJobsConfigVariations:
    """Test filter_jobs with different config variations."""

    def test_custom_exclusion_signals(self):
        """Custom exclusion signals should be respected."""
        config = _default_config()
        config['filtering']['exclusion_signals'] = ['rockstar', 'ninja']
        jobs = [_make_job(title="Rockstar Software Engineer New Grad")]
        result = filter_jobs(jobs, config)
        assert len(result) == 0, "Custom exclusion signal should exclude job"

    def test_custom_max_age_days(self):
        """Custom max_age_days should be respected."""
        config = _default_config()
        config['filtering']['max_age_days'] = 30
        jobs = [_make_job(posted_at=(NOW - timedelta(days=20)).isoformat())]
        result = filter_jobs(jobs, config)
        assert len(result) == 1, "Job should pass with extended max_age_days"

    def test_filters_key_fallback(self):
        """Config with 'filters' key (instead of 'filtering') should work."""
        config = {
            "filters": {  # Using 'filters' instead of 'filtering'
                "max_age_days": 7,
                "new_grad_signals": ["new grad"],
                "exclusion_signals": ["senior"],
                "track_signals": ["software"],
            }
        }
        jobs = [_make_job(title="Software Engineer, New Grad")]
        result = filter_jobs(jobs, config)
        assert len(result) == 1, "Should work with 'filters' key"

    def test_missing_filtering_key_raises_keyerror(self):
        """A config with no 'filtering'/'filters' block is invalid: new_grad_signals is required.

        Pins current behavior explicitly instead of swallowing the error, so a
        silent change (e.g. crashing differently, or quietly passing everything)
        is caught.
        """
        jobs = [
            _make_job(title="New Grad Software Engineer"),
            _make_job(title="Senior New Grad"),
        ]
        with pytest.raises(KeyError, match="new_grad_signals"):
            filter_jobs(jobs, {})


class TestGraduateCohortSignals:
    """Cohort-year and 'Graduate'-suffixed titles must survive the filter.

    Large employers (ByteDance, TikTok, and similar campus programs) title their
    new grad reqs "<Role> Graduate (<Team>) - <Year> Start". Those titles carry no
    "new grad"/"entry level" keyword, so the cohort year and the bare word
    "graduate" are what make them recognizable. The signals live in config.yml,
    so these tests read the real config rather than a fixture — they guard the
    shipped signal list, not just the matching code.
    """

    def _live_config(self) -> dict[str, Any]:
        return _shipped()

    def _job(self, title: str, location: str = "San Jose, California, United States") -> dict[str, Any]:
        return _make_job(title=title, location=location)

    def test_config_lists_current_cohort_years(self) -> None:
        """The config must carry the in-flight cohort years, not just past ones."""
        signals = self._live_config()['filtering']['new_grad_signals']
        for expected in ("2026 start", "2027 start", "2027", "2028 start", "2028"):
            assert expected in signals, f"'{expected}' missing from new_grad_signals"

    def test_config_lists_bare_graduate_signal(self) -> None:
        """'graduate' alone must match "<Role> Graduate (<Team>)" style titles."""
        assert "graduate" in self._live_config()['filtering']['new_grad_signals']

    def test_bare_graduate_title_passes(self) -> None:
        """A "<Role> Graduate" title with no cohort year must pass on "graduate" alone.

        Carries no year and no other new-grad keyword, so deleting "graduate"
        from the config fails this test — which is the point of having it. Note
        "graduate" is not a *strong* signal, so the track signal ("platform" /
        "engineer") is doing required work here.
        """
        jobs = [self._job("Platform Engineer Graduate")]
        result = filter_jobs(jobs, self._live_config())
        assert len(result) == 1

    @pytest.mark.parametrize("title", [
        "2028 | APEJ | Sydney | Corporate Advisory, Classic Group | New Analyst",
        "2028 New Graduate_Aizu_Equipment Engineer",
        "Technology Cohort - 2028 Start",
    ])
    def test_cohort_year_2028_title_passes(self, title: str) -> None:
        assert len(filter_jobs([self._job(title)], self._live_config())) == 1

    @pytest.mark.parametrize("title", [
        "Küchenhilfe (w/m/div.) - befristet bis 31.12.2028",
        "Sachbearbeiter (w/m/div.) Auftragsbearbeitung - Befristet bis 04/2028",
    ])
    def test_contract_end_year_2028_is_not_a_cohort(self, title: str) -> None:
        """A bare 2028 is often a fixed-term end date, so it needs a role word as well."""
        assert filter_jobs([self._job(title)], self._live_config()) == []

    def test_2028_intern_title_stays_out(self) -> None:
        assert filter_jobs([self._job("Assurance Intern - Winter 2028")], self._live_config()) == []

    def test_cohort_year_2027_title_passes(self) -> None:
        """'2027' alone is a strong signal, so no track signal is required."""
        jobs = [self._job("Technology Cohort 2027", location="Seattle, WA")]
        result = filter_jobs(jobs, self._live_config())
        assert len(result) == 1

    def test_real_bytedance_cohort_title_passes(self) -> None:
        """The composite title shape seen in the wild, carrying both new signals."""
        jobs = [self._job("Research Engineer Graduate (Monetization Technology) - 2027 Start")]
        result = filter_jobs(jobs, self._live_config())
        assert len(result) == 1

    def test_graduate_cohort_title_still_excludes_seniority(self) -> None:
        """Cohort signals must not override the seniority exclusion list."""
        jobs = [self._job("Senior Research Engineer Graduate (AML) - 2027 Start")]
        result = filter_jobs(jobs, self._live_config())
        assert len(result) == 0

    def test_graduate_cohort_title_still_excludes_interns(self) -> None:
        """2027 intern reqs remain out of scope — this board tracks full-time roles."""
        jobs = [self._job("Machine Learning Engineer Intern (AML-Ark-US) - 2027 Summer")]
        result = filter_jobs(jobs, self._live_config())
        assert len(result) == 0


class TestExclusionSignalWordBoundaries:
    """Exclusion signals match whole words, not substrings of other words.

    Substring matching dropped legitimate entry-level titles: 'intern' killed
    "Internal Tools"/"International", 'lead' killed "Leadership Development
    Program", and 'manager' killed "Associate Product Manager". These tests run
    against the shipped config.yml list so every intended exclusion is guarded.
    """

    @staticmethod
    def _live_signals() -> list:
        return _shipped()["filtering"]["exclusion_signals"]

    @pytest.mark.parametrize("title", [
        "Software Engineer, Internal Tools - New Grad",
        "International Payments Software Engineer, New Grad",
        "Leadership Development Program - Software Engineer 2026",
        "Associate Product Manager, New Grad",
        "Associate Technical Program Manager, University Grad",
        "Rotational Program - Engineering Leadership Track",
        "Computer Architecture Engineer, New Grad",
        "Software Engineer, Principality Payments",
        "Software Engineer I (Staffing Platform)",
    ])
    def test_non_senior_titles_not_excluded(self, title):
        assert is_title_excluded(title, self._live_signals()) is False

    @pytest.mark.parametrize("title", [
        "Senior Software Engineer",
        "Sr. Software Engineer",
        "Sr Software Engineer",
        "Staff Engineer",
        "Principal Engineer",
        "Lead Software Engineer",
        "Tech Lead, Payments",
        "Team Leads - Platform",
        "Engineering Manager",
        "Product Manager, Payments",
        "Director of Engineering",
        "VP of Engineering",
        "Vice President, Engineering",
        "Head of Platform",
        "Software Architect",
        "Solutions Architects",
        "Distinguished Engineer",
        "Engineering Fellow",
        "Software Engineer (10+ years)",
        "Backend Engineer, 5+ years experience",
    ])
    def test_senior_titles_still_excluded(self, title):
        assert is_title_excluded(title, self._live_signals()) is True

    @pytest.mark.parametrize("title", [
        "Software Engineer Intern",
        "Software Engineering Internship",
        "Summer Internships 2027 - SWE",
        "Interns - Data Science 2027",
        "Machine Learning Engineer Intern (AML-Ark-US) - 2027 Summer",
        "Software Engineer - Intern/Co-op",
        "Software Engineer (Internship)",
    ])
    def test_intern_titles_are_near_misses_never_curated(self, title):
        """Internships left the hard exclusion list: they are published as near misses instead."""
        config = _shipped()
        assert is_internship_title(title, config["filtering"]["internship_signals"]) is True
        assert is_title_excluded(title, self._live_signals()) is False
        curated, near = partition_jobs([_make_job(title=title)], config)
        assert curated == []
        assert [j["near_miss"]["reasons"] for j in near] == [["intern_or_coop"]]

    @pytest.mark.parametrize("title", [
        "Stagiaire - Génie mécanique - Été 2027",
        "Stage - Data Engineer - Services Publics - Nantes",
        "Stage - Ingénieur/e Business Analyst - Energie & Telecom - Ile de France 2027",
        "2027 Summer Capital Markets QTS, Software Developer (Montreal), 4 Months",
        "2027 Summer Leadership Program",
        "Stage d’été 2027 pour nouveaux diplômés",
        "Praktikum Corporate Tax Zürich (Graduate)",
        "Ferialpraktikum 2027 (w/m/div.)",
        "EY Law | Sommerpraktikum 2027",
        "Schülerpraktikum im Bereich Lagerlogistik in Hamburg für 2027 (m/w/d)",
        "Berufsausbildung 2027 - Chemielaborant (m/w/d)",
        "Programa Desenvolve 2026 - Estágio em Gestão de Projetos",
        "2028 Global Investment Banking Sophomore Analyst Program - Latin America Advisory",
        "Global Markets Public Sector Banking Summer Credit Analyst Program -2028",
        "PJT 2027 Spring Insight Programme (London)",
        "2027 Industrial Placement - Consulting (People & Change) - Belfast",
        "12-Month Placement Programme, Audit - Bristol (July 2027)",
        "2027 Wealth Management, Summer Product Design (4-16 Months)",
        "Ausbildung Mechatroniker/in (d/m/w) 2027",
        "Duales Studium (DHBW) - Informatik (d/m/w) 2027",
        "Apprentice – Associate Data Scientist (AI & Data)",
        "2027 Operations Analyst Degree Apprenticeship Programme London",
    ])
    def test_student_programs_and_apprenticeships_are_near_misses(self, title):
        curated, near = partition_jobs([_make_job(title=title)], _shipped())
        assert curated == []
        assert [j["near_miss"]["reasons"] for j in near] == [["intern_or_coop"]]

    @pytest.mark.parametrize("title", [
        "Data Scientist, New Grad (12-month FTC)",
        "Junior Analyst Qualitätskontrolle (all genders) – befristet auf 2 Jahre",
        "Quality Engineer II - Post-Market Trending - 18 Month Defined Term",
        "2026-2027 Substitute Teacher",
    ])
    def test_fixed_term_and_substitute_titles_are_out(self, title):
        assert partition_jobs([_make_job(title=title)], _shipped()) == ([], [])

    @pytest.mark.parametrize("title", [
        "Junior Software Engineer, Early Stage Products",
        "Tax Associate, State and Local Tax - Summer 2027 (Pittsburgh)",
        "New Grad Engineer I: Rail & Transit – Summer 2027",
        "Operations & Finance Leadership Program (Summer 2027 Start)",
        "Nurse Extern II - ICU - May 2027 Grads",
        "Junior Data Analyst - unbefristet",
        "New Grad Process Engineer, Upper Stage - Propulsion",
        "Junior Software Engineer, Early Stage - Platform",
        "New Grad Software Engineer (2027 Summer Start)",
    ])
    def test_similar_full_time_titles_stay_on_the_board(self, title):
        assert len(filter_jobs([_make_job(title=title)], _shipped())) == 1

    def test_filter_jobs_keeps_internal_tools_new_grad(self):
        jobs = [_make_job(title="Software Engineer, Internal Tools - New Grad")]
        assert len(filter_jobs(jobs, _default_config())) == 1

    def test_filter_jobs_keeps_leadership_development_program(self):
        jobs = [_make_job(title="Software Engineer New Grad - Leadership Development Program")]
        assert len(filter_jobs(jobs, _default_config())) == 1

    def test_filter_jobs_still_drops_intern(self):
        jobs = [_make_job(title="Software Engineer Intern, New Grad")]
        assert len(filter_jobs(jobs, _default_config())) == 0

# ---------------------------------------------------------------------------
# Precision: co-ops / students never reach the board; every profession is in scope
# ---------------------------------------------------------------------------

def _precision_config():
    """Production-shaped config: strong signals pass without a track signal."""
    config = _default_config()
    config["filtering"].update(
        strong_new_grad_signals=["new grad", "new graduate", "2027"],
        new_grad_signals=["new grad", "new graduate", "junior", "associate", "2027", "software engineer"],
        exclusion_signals=["senior", "intern", "co-op", "coop", "student", "summer analyst", "summer associate"],
        track_signals=["software", "engineer", "developer", "data", "quantitative", "marketing", "nurse", "analyst"],
    )
    return config


class TestCoopAndStudentExclusion:
    @pytest.mark.parametrize(
        "title",
        [
            "Software Engineering Co-op (Fall/Spring 2027)",
            "Mechanical Engineering Co-Op - Spring 2027",
            "Winter 2027: AI Developer Coop (8 months)",
            "College Co-Op Student - Distribution Engineering - Winter 2027",
            "Registered Nursing Student Fall 2026",
            "Functions - Internal Audit, Summer Analyst, Dallas - USA, 2027",
            "2027 Capital Markets, Global Investment Banking Summer Associate",
        ],
    )
    def test_program_titles_are_excluded(self, title):
        assert filter_jobs([_make_job(title=title)], _precision_config()) == []

    def test_new_grad_software_engineer_still_passes(self):
        jobs = [_make_job(title="New Graduate Engineer, Software (Application Software)")]
        assert len(filter_jobs(jobs, _precision_config())) == 1


class TestEveryProfessionIsInScope:
    """The board covers every field: a new-grad signal plus any configured track word passes."""

    @pytest.mark.parametrize(
        "title",
        [
            "New Graduate Registered Nurse (RN) - Neuro Med/Surg",
            "Junior Marketing Analyst",
            "Associate Data Analyst",
            "Investment Banking Analyst - 2027 Start",
        ],
    )
    def test_non_software_new_grad_titles_pass(self, title):
        assert len(filter_jobs([_make_job(title=title)], _precision_config())) == 1

    def test_bare_new_grad_signal_without_a_role_word_is_still_rejected(self):
        assert filter_jobs([_make_job(title="Associate")], _precision_config()) == []
