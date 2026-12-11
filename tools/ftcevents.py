"""Fetch a private, pre-event snapshot from the FTC Events API."""

import argparse
import base64
from datetime import datetime, timezone
from http.client import HTTPException
import json
import os
from pathlib import Path
import re
import stat
import sys
import tempfile
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import HTTPRedirectHandler, ProxyHandler, Request, build_opener


API_BASE = "https://ftc-api.firstinspires.org/v2.0"
TIMEOUT = 10
MAX_REQUESTS = 5
MAX_RESPONSE_BYTES = 8 * 1024 * 1024
STATION = re.compile(r"(red|blue)\s*([1-9][0-9]*)", re.IGNORECASE | re.ASCII)


class CacheError(Exception):
    """An operator-facing error with no remote body or credential details."""


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        # A redirect must never forward the Authorization header.
        return None


def authorization(path):
    try:
        flags = os.O_RDONLY | os.O_BINARY if os.name == "nt" else os.O_RDONLY
        if os.name == "posix":
            flags |= os.O_NOFOLLOW | os.O_NONBLOCK
        elif not stat.S_ISREG(path.lstat().st_mode):
            raise CacheError("El archivo de credenciales debe ser regular.")
        fd = os.open(path, flags)
        try:
            metadata = os.fstat(fd)
            if not stat.S_ISREG(metadata.st_mode):
                raise CacheError("El archivo de credenciales debe ser regular.")
            if os.name == "posix" and stat.S_IMODE(metadata.st_mode) != 0o600:
                raise CacheError("El archivo de credenciales debe tener permisos 0600.")
            with os.fdopen(fd, "rb", closefd=False) as file:
                raw = file.read(4097)
        finally:
            os.close(fd)
    except OSError:
        raise CacheError("No se pudo abrir el archivo de credenciales.") from None

    line = raw.removesuffix(b"\n").removesuffix(b"\r")
    username, separator, token = line.partition(b":")
    if (
        len(raw) > 4096
        or not separator
        or not username
        or not token
        or username != username.strip()
        or token != token.strip()
        or any(byte < 32 or byte == 127 for byte in line)
    ):
        raise CacheError("El archivo de credenciales requiere una sola línea con formato usuario:token.")
    return "Basic " + base64.b64encode(line).decode("ascii")


def request_json(opener, auth, endpoint, *, optional=False):
    request = Request(
        API_BASE + endpoint,
        headers={"Authorization": auth, "Accept": "application/json"},
        method="GET",
    )
    try:
        with opener.open(request, timeout=TIMEOUT) as response:
            if optional and response.status == 204:
                return {"schedule": []}
            payload = response.read(MAX_RESPONSE_BYTES + 1)
    except HTTPError as error:
        error.close()
        if optional and error.code in (404, 501, 503):
            return {"schedule": []}
        raise CacheError(f"FTC Events respondió HTTP {error.code}.") from None
    except (OSError, HTTPException):
        raise CacheError("No se pudo obtener respuesta de FTC Events.") from None

    if len(payload) > MAX_RESPONSE_BYTES:
        raise CacheError("La respuesta de FTC Events supera el tamaño permitido.")
    try:
        return json.loads(payload)
    except (ValueError, RecursionError):
        raise CacheError("FTC Events devolvió JSON inválido.") from None


def object_rows(data, key, *, allow_missing=False):
    if isinstance(data, dict) and (key in data or allow_missing):
        values = data.get(key)
        if values is None:
            return []
        if isinstance(values, list) and all(isinstance(row, dict) for row in values):
            return values
    raise CacheError("La respuesta JSON no tiene la estructura esperada.")


def positive_number(value):
    if type(value) is not int or value <= 0:
        raise CacheError("FTC Events devolvió un número de equipo o MATCH inválido.")
    return value


def fetch_teams(get, season, event):
    url = f"/{season}/teams"
    data = get(f"{url}?{urlencode({'eventCode': event})}")
    entries = object_rows(data, "teams")
    pages = data.get("pageTotal", 1)
    if type(pages) is not int or pages < 0:
        raise CacheError("FTC Events devolvió un total de páginas inválido.")
    if pages > MAX_REQUESTS - 1:
        raise CacheError("La lista completa de equipos no cabe en el límite de 5 solicitudes.")
    for page in range(2, pages + 1):
        query = urlencode({"eventCode": event, "page": page})
        response = get(f"{url}?{query}")
        entries.extend(object_rows(response, "teams"))
        if response.get("pageCurrent", page) != page or response.get("pageTotal", pages) != pages:
            raise CacheError("La paginación de equipos cambió durante la consulta.")

    teams = {}
    for entry in entries:
        number = positive_number(entry.get("teamNumber"))
        name = entry.get("nameShort") or entry.get("nameFull")
        city = entry.get("city")
        if (name is not None and not isinstance(name, str)) or (city is not None and not isinstance(city, str)):
            raise CacheError("FTC Events devolvió datos de equipo inválidos.")
        teams[number] = {"number": number, "name": name, "city": city}
    return [teams[number] for number in sorted(teams)]


def parse_start(value):
    if not isinstance(value, str) or "T" not in value:
        raise CacheError("Hay un horario de Qualification inválido.")
    try:
        normalized = value[:-1] + "+00:00" if value.endswith("Z") else value
        return datetime.fromisoformat(normalized)
    except ValueError:
        raise CacheError("Hay un horario de Qualification inválido.") from None


def fetch_schedule(get, season, event, *, include_hybrid):
    url = f"/{season}/schedule/{event}"
    schedules = [get(f"{url}?tournamentLevel=qual")]
    if include_hybrid:
        schedules.append(get(f"{url}/qual/hybrid", optional=True))
    matches = {}
    # Prefer the planned schedule and fill in missing matches or slots from hybrid.
    for data in schedules:
        for entry in object_rows(data, "schedule"):
            number = positive_number(entry.get("matchNumber"))
            match = matches.setdefault(number, {"start": None, "slots": {}})
            start = entry.get("startTime")
            if match["start"] is None and start is not None:
                parse_start(start)
                match["start"] = start
            for team in object_rows(entry, "teams", allow_missing=True):
                station = team.get("station")
                team_number = team.get("teamNumber")
                slot = STATION.fullmatch(station) if isinstance(station, str) else None
                if slot and team_number not in (None, 0):
                    key = (slot[1].lower(), int(slot[2]))
                    match["slots"].setdefault(key, positive_number(team_number))

    schedule = []
    for number, match in sorted(matches.items()):
        slots = sorted(match["slots"].items())
        schedule.append({
            "label": f"Q{number}",
            "start": match["start"],
            "red": [team for (color, _), team in slots if color == "red"],
            "blue": [team for (color, _), team in slots if color == "blue"],
        })
    return schedule


def write_cache(path, data):
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, encoding="utf-8", delete=False) as file:
            temporary = Path(file.name)
            if os.name == "posix":
                os.fchmod(file.fileno(), 0o600)
            json.dump(data, file, ensure_ascii=False, indent=2)
            file.write("\n")
            file.flush()
            os.fsync(file.fileno())
        os.replace(temporary, path)
    except OSError:
        raise CacheError("No se pudo escribir la caché local.") from None
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def fetch_cache(season, event, credentials, output):
    if not 1000 <= season <= 9999 or not re.fullmatch(r"[A-Za-z0-9]{3,}", event):
        raise CacheError("Indica un año de cuatro dígitos y un código de evento alfanumérico válido.")
    if credentials.resolve() == output.resolve() or (
        output.exists() and credentials.exists() and credentials.samefile(output)
    ):
        raise CacheError("La caché y las credenciales requieren archivos distintos.")
    auth = authorization(credentials)
    opener = build_opener(ProxyHandler({}), NoRedirect())
    requests = 0

    def get(endpoint, *, optional=False):
        nonlocal requests
        if requests >= MAX_REQUESTS:
            raise CacheError("Se alcanzó el límite de 5 solicitudes a FTC Events.")
        requests += 1
        return request_json(opener, auth, endpoint, optional=optional)

    event = event.upper()
    teams = fetch_teams(get, season, event)
    schedule = fetch_schedule(get, season, event, include_hybrid=requests < MAX_REQUESTS - 1)
    cache = {
        "fetched_at": datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z"),
        "season": season,
        "event": event,
        "teams": teams,
        "schedule": schedule,
    }
    write_cache(output, cache)
    return cache


def show_cache(path):
    try:
        with path.open(encoding="utf-8") as file:
            cache = json.load(file)
    except (OSError, ValueError, RecursionError):
        raise CacheError("No se pudo leer la caché local.") from None
    teams = object_rows(cache, "teams")
    times = [
        (parse_start(match["start"]).replace(tzinfo=None), match["start"])
        for match in object_rows(cache, "schedule") if match.get("start") is not None
    ]
    print(f"Equipos: {len(teams)}")
    if times:
        print(f"Qualification (hora del evento): {min(times)[1]} a {max(times)[1]}")
    else:
        print("Sin horarios de Qualification publicados.")


def main(argv=None):
    parser = argparse.ArgumentParser(description="Caché previa al evento de FTC Events.")
    subcommands = parser.add_subparsers(dest="command", required=True)
    fetch = subcommands.add_parser("fetch", help="Descargar equipos y horarios de Qualification.")
    fetch.add_argument("--season", required=True, type=int)
    fetch.add_argument("--event", required=True)
    fetch.add_argument("--creds", required=True, type=Path)
    fetch.add_argument("--out", required=True, type=Path)
    show = subcommands.add_parser("show", help="Leer el resumen de una caché local.")
    show.add_argument("--cache", required=True, type=Path)
    args = parser.parse_args(argv)

    try:
        if args.command == "fetch":
            cache = fetch_cache(args.season, args.event, args.creds, args.out)
            print(f"Caché guardada. Equipos: {len(cache['teams'])}. MATCHES: {len(cache['schedule'])}.")
        else:
            show_cache(args.cache)
    except CacheError as error:
        print(error, file=sys.stderr)
        return 1
    except (OSError, RuntimeError):
        print("No se pudo acceder a un archivo local.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
