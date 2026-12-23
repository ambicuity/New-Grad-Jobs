"""Regional eligibility by country, work mode and ambiguous abbreviations."""

from ngj.locations import is_valid_location


def test_unknown_location_and_workday_counts() -> None:
    for location in (None, "", "   ", "6 Locations", "1 Location", "Multiple Locations"):
        assert is_valid_location(location), location
    assert not is_valid_location("3 Locations, Germany")


def test_named_locations_and_disambiguation() -> None:
    for location in (
        "San Francisco, California", "Mountain View", "Indianapolis, Indiana", "New Mexico",
        "Montreal", "London, Ontario", "Karnataka, India", "Bangalore, India", "Washington, D.C.",
        "Humacao, Puerto Rico, United States of America",
        "London, England", "Melbourne, Victoria, Australia", "Sydney, NSW", "Belfast, Northern Ireland",
        "GB - Edinburgh", "AUS - Brisbane", "Newcastle NSW 2300", "IND-BLR-Divyasree Technopolis",
        "Cardiff", "Hobart", "Pittsburgh PA, 15212, 320 E N Ave.",
        "IN.Gurgaon.DLF Cyber City", "IND.Pune", "Trivandrum", "Gandhinagar", "Vadodara",
        "Guwahati, AS", "Remote - Meghalaya", "Ranchi, Jharkhand", "Chennai, TN",
        "Fyshwick, ACT 2609", "CA.ON.Pickering.1340 Pickering Parkway", "Granby, QC, CAN",
        "Watford, HER WD17 1TX", "Bedford TX", "SSC Irving TX", "Waltham Abbey, ESS EN9 1BY",
        "HYDERABAD OFFICE APAC PSC GDOP", "Sydney (APAC)", "London - EMEA", "IND_Pune_Maharashtra",
        "PICKLE RESEARCH CAMPUS", "Cleveland Clinic Main Campus", "Harlow, Essex", "Glenrothes, Fife",
    ):
        assert is_valid_location(location), location
    for location in (
        "Dublin, Ireland", "München, Germany", "Vienna, Austria", "Singapore", "Auckland, NZ",
        "Hyderabad, Pakistan (APAC)", "London, France - EMEA", "Remote - APAC", "Georgia, Europe",
    ):
        assert not is_valid_location(location), location


def test_region_codes_require_context() -> None:
    for location in (
        "Austin, TX", "Portland, OR", "Indianapolis, iN", "Detroit, MI", "Baton Rouge, LA, US",
        "Toronto, ON, CA", "KA, IN", "Remote, IN", "USA.VA.Reston", "AZ - Scottsdale",
        "Boise, ID - Main Site", "Remote - UT", "NC01 - Raleigh", "Manassas, VA - Fab 6",
    ):
        assert is_valid_location(location), location
    # City substrings and overlapping ISO codes must not become US states.
    for location in (
        "Berlin, DE", "Bogotá, CO", "Milan, MI, Italy", "Lagos, LA, Nigeria", "CZE - Brno Modrice DC",
        "Warsaw, PL", "Lahore, Pakistan", "Beijing, China", "Rome, Italy", "Shanghai, China", "Aarhus, Denmark",
        "Amsterdam, NH", "Berlin, DE - Office", "ACT Solutions", "CA.Poland",
    ):
        assert not is_valid_location(location), location


def test_work_mode_alone_or_any_eligible_segment_passes() -> None:
    for location in (
        "Worldwide", "Remote", "Remote - US", "US Remote", "Remote (United States)", "United States | Remote",
        "Remote-US-MA", "Remote - US West", "Remote from the US", "Remote - North America", "Remote, Americas",
        "Remote - Canada: Select locations", "Ontario, Canada (Remote)", "Remote - India", "Remote, Global",
        "All Remote Locations", "San Francisco Bay Area or Remote", "Remote, Canada; Remote, Israel; Remote, UK",
        "Hybrid - San Francisco", "In-Office", "United Sates, Remote",
        "Remote, UK", "Remote - United Kingdom", "Remote - AU", "Remote - Australia", "Remote - GB",
    ):
        assert is_valid_location(location), location


def test_foreign_remote_roles_require_worldwide_mode() -> None:
    for location in (
        "Remote - Germany", "Remote - Ireland", "Remote - Austria", "Remote Poland", "EMEA - Remote",
        "Germany (Remote)", "Madrid, Spain; Remote - Spain", "Remote - Latin America",
    ):
        assert not is_valid_location(location), location
        assert is_valid_location(location, worldwide=True), location
