"""
Macros for @rules_img image pushing plus writing the push manifest to a required location.

`push_with_write_manifest` pushes an image and, at runtime, copies the rules_img deploy
manifest to the path in the BAZEL_OUTPUT_PATH env var, so an external deployer can consume it.
"""

load("@rules_img//img:providers.bzl", "DeployInfo")
load("@rules_img//img:push.bzl", "image_push")
load("@rules_multirun//:defs.bzl", "multirun")
load("@rules_shell//shell:sh_binary.bzl", "sh_binary")

def _extract_push_manifest_impl(ctx):
    return [DefaultInfo(files = depset([ctx.attr.push[DeployInfo].deploy_manifest]))]

_extract_push_manifest = rule(
    implementation = _extract_push_manifest_impl,
    attrs = {
        "push": attr.label(
            mandatory = True,
            providers = [DeployInfo],
        ),
    },
    doc = "Extracts the push manifest from a @rules_img image_push target.",
)

def _push_with_write_manifest_impl(name, visibility, tags, **kwargs):
    image_push(
        name = name + ".push_only",
        visibility = visibility,
        tags = tags,
        **kwargs
    )

    _extract_push_manifest(
        name = name + "_manifest",
        push = name + ".push_only",
        tags = tags,
    )

    sh_binary(
        name = name + ".write_manifest_only",
        srcs = ["//bazel/macros:copy_file.bash"],
        data = [name + "_manifest"],
        args = ["$(rlocationpath {})".format(name + "_manifest")],
        deps = ["@rules_shell//shell/runfiles"],
        tags = tags,
        visibility = visibility,
    )

    multirun(
        name = name,
        commands = [
            name + ".push_only",
            name + ".write_manifest_only",
        ],
        tags = tags,
        visibility = visibility,
    )

push_with_write_manifest = macro(
    inherit_attrs = image_push,
    implementation = _push_with_write_manifest_impl,
    doc = "Push an image and write its push manifest to the BAZEL_OUTPUT_PATH path at runtime.",
)
