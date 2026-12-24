from numpy import float64
from numpy.typing import NDArray

__version__: str
COLOR_RAMPS: list[str]
THEMES: list[str]

def check(chart: str, columns: list[NDArray[float64]]) -> None: ...
def render(
    page: str, columns: list[NDArray[float64]], format: str, scale: float, font: bytes | None
) -> bytes: ...
def corner_frequencies(numerator: list[float], denominator: list[float]) -> NDArray[float64]: ...
def response(
    numerator: list[float], denominator: list[float], omega: NDArray[float64]
) -> tuple[NDArray[float64], NDArray[float64]]: ...
def fit(
    x: NDArray[float64], y: NDArray[float64], model: str, offset: float, log_x: bool
) -> tuple[str, float, float, list[tuple[str, float]], list[list[float]]]: ...
