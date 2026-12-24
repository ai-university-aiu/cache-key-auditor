import importlib
import subprocess
name = input()
importlib.import_module(name)
subprocess.run(["date"])
open(name).read()
eval(name)
