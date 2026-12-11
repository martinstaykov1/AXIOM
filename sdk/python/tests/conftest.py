"""Pytest fixtures: import path setup and loopback fake-server clients."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
SDK_DIR = HERE.parent
for _path in (str(SDK_DIR), str(HERE)):
    if _path not in sys.path:
        sys.path.insert(0, _path)

from axiom_sdk import AxiomAdminClient, AxiomClient
from support import ADMIN_TOKEN, API_TOKEN, FakeAxiomServer


@pytest.fixture
def server():
    """Fresh loopback fake gateway for one test."""
    fake = FakeAxiomServer()
    fake.start()
    try:
        yield fake
    finally:
        fake.close()


@pytest.fixture
def client(server):
    """Public API client bound to the fake gateway."""
    with AxiomClient(server.base_url, API_TOKEN) as api_client:
        yield api_client


@pytest.fixture
def admin_client(server):
    """Administrative client bound to the fake gateway."""
    with AxiomAdminClient(server.base_url, ADMIN_TOKEN) as admin:
        yield admin
