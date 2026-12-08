"""
Local dev macro for @rules_img images.

`local_dev_image` builds an image, pushes it to a local container registry, and runs it
in the local docker daemon, all from a single `bazel run` invocation.
"""

load("@rules_img//img:push.bzl", "image_push")
load("@rules_shell//shell:sh_binary.bzl", "sh_binary")

_LOCAL_REGISTRY = "//bazel/deploy:local_registry"
_LOCAL_REGISTRY_CONTAINER = "//bazel/deploy:local_registry_container"

def local_dev_image(
        name,
        image,
        repository,
        container_name,
        port,
        tag = "dev",
        visibility = None):
    image_push(
        name = name + ".local_push",
        image = image,
        registry = "{{.REGISTRY}}",
        build_settings = {"REGISTRY": _LOCAL_REGISTRY},
        repository = repository,
        tag = tag,
        visibility = visibility,
    )

    sh_binary(
        name = name,
        srcs = ["//bazel/macros:dev_run.bash"],
        data = [name + ".local_push"],
        args = [
            "$(rlocationpath {}.local_push)".format(name),
            "$(LOCAL_REGISTRY)",
            repository,
            tag,
            container_name,
            port,
            "$(LOCAL_REGISTRY_CONTAINER)",
        ],
        toolchains = [
            _LOCAL_REGISTRY,
            _LOCAL_REGISTRY_CONTAINER,
        ],
        deps = ["@rules_shell//shell/runfiles"],
        visibility = visibility,
    )
