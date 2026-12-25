import json
from pathlib import Path


def daily_totals(entries):
    subtotal = sum(entries)
    return subtotal + delivery_fee


def invoice(customer):
    label = customer.strip()
    return f"Invoice for {customer}: {total}"


def archive():
    return output_directory / "invoices.json"
