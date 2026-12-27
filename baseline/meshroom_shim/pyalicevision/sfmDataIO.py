import json

VIEWS, INTRINSICS, EXTRINSICS = 1, 2, 4


def load(data, path, flags):
    """Views of a JSON `.sfm` file; poses and intrinsics are not read."""
    with open(path) as file:
        data.views = {view["viewId"]: view for view in json.load(file)["views"]}
    return True
