#!/usr/bin/env python3
"""Lelang Kopi Temanggung — Stellar testnet demo driver (Python).

Same flow as scripts/demo.sh, for environments where the stellar CLI
cannot reach the RPC endpoint. Generates/funds testnet-only accounts
(.env, chmod 600), deploys the contract with native XLM (SAC) as the
escrow token, and runs the 3-lot auction end-to-end, printing every
transaction hash. Testnet only — no real funds.

Requires: pip install stellar-sdk, and the built wasm
(stellar contract build, or cargo build --target wasm32v1-none --release).
"""
import os
import sys
import time

import requests
from stellar_sdk import Keypair, Network, SorobanServer, TransactionBuilder, scval
from stellar_sdk.exceptions import PrepareTransactionException

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RPC_URL = os.environ.get(
    "RPC_URL", "https://soroban-rpc.testnet.stellar.gateway.fm"
)
PASSPHRASE = Network.TESTNET_NETWORK_PASSPHRASE
XLM = 10_000_000
NAMES = ["seller", "rina", "agus", "dewi", "budi"]
WASM = os.path.join(ROOT, "target/wasm32v1-none/release/lelang_kopi.wasm")
# Native XLM Stellar Asset Contract on testnet.
TOKEN_ID = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC"

server = SorobanServer(RPC_URL)
log_lines = []


def say(msg=""):
    print(msg, flush=True)
    log_lines.append(str(msg))


def load_or_create_env():
    env_path = os.path.join(ROOT, ".env")
    env = {}
    if os.path.exists(env_path):
        for line in open(env_path):
            if "=" in line:
                k, v = line.strip().split("=", 1)
                env[k] = v
    if not all(f"{n.upper()}_SECRET" in env for n in NAMES):
        say("== Generating fresh testnet-only identities ==")
        for name in NAMES:
            kp = Keypair.random()
            env[f"{name.upper()}_SECRET"] = kp.secret
            env[f"{name.upper()}_PUBLIC"] = kp.public_key
        with open(env_path, "w") as f:
            for k, v in env.items():
                f.write(f"{k}={v}\n")
        os.chmod(env_path, 0o600)
    return env


def fund(env):
    for name in NAMES:
        pub = env[f"{name.upper()}_PUBLIC"]
        say(f"Funding {name} ({pub}) via friendbot...")
        try:
            requests.get(
                "https://friendbot.stellar.org/", params={"addr": pub}, timeout=60
            )
        except requests.RequestException as e:
            say(f"  friendbot: {e} (may already be funded)")
    time.sleep(5)


def submit(kp, build_fn, label):
    """Build, simulate/assemble, sign, send, wait. Returns (hash, result)."""
    account = server.load_account(kp.public_key)
    tx = TransactionBuilder(account, PASSPHRASE, base_fee=100_000)
    build_fn(tx)
    tx = tx.set_timeout(120).build()
    try:
        tx = server.prepare_transaction(tx)
    except PrepareTransactionException as e:
        say(f"-- {label}: SIMULATION FAILED: {e}")
        raise
    tx.sign(kp)
    resp = server.send_transaction(tx)
    if str(resp.status).endswith("ERROR"):
        raise RuntimeError(f"{label}: send error {resp.error_result_xdr}")
    tx_hash = resp.hash
    for _ in range(90):
        try:
            got = server.get_transaction(tx_hash)
        except Exception:
            time.sleep(2)
            continue
        if str(got.status).endswith("SUCCESS"):
            say(f"-- {label}: tx {tx_hash}")
            return tx_hash, got
        if str(got.status).endswith("FAILED"):
            raise RuntimeError(f"{label}: tx {tx_hash} FAILED")
        time.sleep(2)
    raise RuntimeError(f"{label}: tx {tx_hash} not confirmed in time")


def invoke(env, actor, fn, args, label):
    kp = Keypair.from_secret(env[f"{actor.upper()}_SECRET"])
    return submit(
        kp,
        lambda tx: tx.append_invoke_contract_function_op(
            contract_id=env["CONTRACT_ID"], function_name=fn, parameters=args
        ),
        label,
    )


def return_value(got):
    from stellar_sdk import xdr as stellar_xdr

    meta = stellar_xdr.TransactionMeta.from_xdr(got.result_meta_xdr)
    m = meta.v4 if meta.v4 is not None else meta.v3
    return m.soroban_meta.return_value


def deploy(env):
    seller = Keypair.from_secret(env["SELLER_SECRET"])
    wasm = open(WASM, "rb").read()
    _, got = submit(
        seller, lambda tx: tx.append_upload_contract_wasm_op(wasm), "upload wasm"
    )
    wasm_id = return_value(got).bytes.sc_bytes.hex()
    say(f"Wasm hash: {wasm_id}")

    _, got = submit(
        seller,
        lambda tx: tx.append_create_contract_op(
            wasm_id=bytes.fromhex(wasm_id),
            address=seller.public_key,
            constructor_args=[scval.to_address(TOKEN_ID)],
        ),
        "create contract",
    )
    contract_id = scval.from_address(return_value(got)).address
    env["CONTRACT_ID"] = contract_id
    with open(os.path.join(ROOT, ".env"), "a") as f:
        f.write(f"CONTRACT_ID={contract_id}\n")
    say(f"Contract ID: {contract_id}")
    return contract_id


def main():
    env = load_or_create_env()
    fund(env)
    if "CONTRACT_ID" not in env:
        deploy(env)
    else:
        say(f"Contract ID: {env['CONTRACT_ID']}")

    duration, anti_snipe, ship_win, receipt_win = 90, 20, 90, 90

    def create_lot(village, altitude, varietal, process, weight, cupping, reserve_xlm):
        invoke(
            env,
            "seller",
            "create_lot",
            [
                scval.to_address(env["SELLER_PUBLIC"]),
                scval.to_string(village),
                scval.to_uint32(altitude),
                scval.to_string(varietal),
                scval.to_string(process),
                scval.to_uint32(weight),
                scval.to_uint32(cupping),
                scval.to_uint32(2026),
                scval.to_int128(reserve_xlm * XLM),
                scval.to_uint64(duration),
                scval.to_uint64(anti_snipe),
                scval.to_uint64(ship_win),
                scval.to_uint64(receipt_win),
            ],
            f"create_lot {village} (reserve {reserve_xlm} XLM)",
        )

    say("== Creating 3 lots ==")
    create_lot("Kledung", 1400, "arabika", "natural", 10_000, 86, 2)
    create_lot("Wonokerso", 1200, "arabika", "washed", 25_000, 84, 3)
    create_lot("Ngadirejo", 900, "robusta", "honey", 50_000, 80, 1)

    def bid(actor, lot_id, amount_xlm_times_10, label):
        invoke(
            env,
            actor,
            "bid",
            [
                scval.to_address(env[f"{actor.upper()}_PUBLIC"]),
                scval.to_uint64(lot_id),
                scval.to_int128(amount_xlm_times_10 * XLM // 10),
            ],
            label,
        )

    say("== Bidding war on LOT-1 (2 -> 4 XLM); LOT-3 single bid; LOT-2 none ==")
    bid("rina", 1, 20, "rina bids 2 XLM on LOT-1")
    bid("agus", 1, 25, "agus bids 2.5 XLM on LOT-1")
    bid("dewi", 1, 30, "dewi bids 3 XLM on LOT-1")
    bid("budi", 1, 35, "budi bids 3.5 XLM on LOT-1")
    bid("rina", 1, 40, "rina bids 4 XLM on LOT-1")
    bid("agus", 3, 10, "agus bids 1 XLM on LOT-3")

    say(f"Waiting for bidding windows to end ({duration}s + margin)...")
    time.sleep(duration + 15)

    say("== Closing all lots ==")
    for lot_id in (1, 2, 3):
        invoke(
            env,
            "seller",
            "close_lot",
            [scval.to_uint64(lot_id)],
            f"close LOT-{lot_id}" + (" (no winner)" if lot_id == 2 else ""),
        )

    say("== LOT-1: ship -> confirm -> seller paid; outbid refunds claimed ==")
    invoke(
        env,
        "seller",
        "mark_shipped",
        [
            scval.to_address(env["SELLER_PUBLIC"]),
            scval.to_uint64(1),
            scval.to_string("JNE REG JT1234567890"),
        ],
        "mark LOT-1 shipped",
    )
    invoke(
        env,
        "rina",
        "confirm_receipt",
        [scval.to_address(env["RINA_PUBLIC"]), scval.to_uint64(1)],
        "rina confirms receipt LOT-1",
    )
    for actor, label in [
        ("seller", "seller claims 4 XLM proceeds"),
        ("agus", "agus claims outbid refund 2.5"),
        ("dewi", "dewi claims outbid refund 3"),
        ("budi", "budi claims outbid refund 3.5"),
        ("rina", "rina claims outbid refund 2"),
    ]:
        invoke(
            env,
            actor,
            "claim",
            [scval.to_address(env[f"{actor.upper()}_PUBLIC"])],
            label,
        )

    say(f"Waiting past LOT-3 ship deadline ({ship_win}s + margin)...")
    time.sleep(ship_win + 15)

    say("== LOT-3: seller never shipped -> winner refunded in full ==")
    invoke(env, "agus", "claim_refund", [scval.to_uint64(3)], "claim_refund LOT-3")
    invoke(
        env,
        "agus",
        "claim",
        [scval.to_address(env["AGUS_PUBLIC"])],
        "agus claims 1 XLM refund",
    )

    say("== Final lot states (simulated get_lot) ==")
    seller = Keypair.from_secret(env["SELLER_SECRET"])
    for lot_id in (1, 2, 3):
        account = server.load_account(seller.public_key)
        tx = (
            TransactionBuilder(account, PASSPHRASE, base_fee=100_000)
            .append_invoke_contract_function_op(
                contract_id=env["CONTRACT_ID"],
                function_name="get_lot",
                parameters=[scval.to_uint64(lot_id)],
            )
            .set_timeout(60)
            .build()
        )
        sim = server.simulate_transaction(tx)
        say(f"LOT-{lot_id}: {sim.results[0].xdr if sim.results else sim.error}")

    say(f"Demo done. Contract: {env['CONTRACT_ID']}")
    say(
        "Verify on https://stellar.expert/explorer/testnet/contract/"
        + env["CONTRACT_ID"]
    )
    with open(os.path.join(ROOT, "demo-output.log"), "w") as f:
        f.write("\n".join(log_lines) + "\n")


if __name__ == "__main__":
    sys.exit(main())
