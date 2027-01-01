"""Faz os gráficos do matplotlib aparecerem no notebook do latty."""

import sys

from matplotlib.backend_bases import FigureManagerBase
from matplotlib.backends.backend_agg import FigureCanvasAgg

FigureCanvas = FigureCanvasAgg
FigureManager = FigureManagerBase


def show(*args, **kwargs):
    sys.modules["__latty__"].show_figures()
