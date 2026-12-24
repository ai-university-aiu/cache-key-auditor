from kfp import dsl
import time


@dsl.component(base_image="python:3.11", packages_to_install=["numpy==2.1.0", "pandas"])
def stamp(rows: int) -> str:
    import time
    import uuid
    return f"{time.time()}-{uuid.uuid4()}"


@dsl.component(base_image="python@sha256:2222222222222222222222222222222222222222222222222222222222222222")
def live(rows: int):
    import datetime
    print(datetime.datetime.now())


@dsl.pipeline
def flow():
    stamp(rows=1)
    live(rows=1).set_caching_options(False)
